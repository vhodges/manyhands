---
id: 01M7ZBC57ZWK73V9Q9RQTNS76E
title: Implementation Queues
manyhands_managed: true
manyhands_kind: document
---
# Implementation Queues

These form the foundation for a set of features that implement the autonomous software factory pattern (basically a fancy Ralph loop): agents take tickets from queues, implement, review and close them, and a person approves every change before it merges.

`scripts/ticket-loop` does this in a rudimentary way for Manyhands today. It should be a first-class feature of Manyhands instead: optional, and configurable enough that others can use it with their own agents and their own workflow.

This is a pre-PRD design. Its high-level shape was worked out on 2026-12-04 (see the decision record at the end), so that a PRD and an RFC can follow. Anything marked *(proposed)* is a suggestion that has not been agreed yet; the list at the end collects them.

## Goals

- Process tickets across repos unattended, with one machine running the whole factory.
- A person decides what enters the factory, by putting a ticket in a queue, and approves every change before it merges.
- Agents, their duties and the workflow are configuration, not built in, so the feature is reusable. A repo with no definitions works exactly as it does today.
- Agents hold no publishing or forge credentials; the only credential in a sandbox is the harness's own model login. Everything agents do reaches the remote through the dispatcher.

## Not in this wave

- More than one dispatcher working the same queues, or a factory spread over several machines.
- Pull-request repos. Manyhands has no forge API, so the dispatcher could neither open nor watch a pull request, and the forge merge would be a second approval. The dispatcher refuses to run on a pull-request repo.
- macOS and Windows. Bubblewrap is Linux-only, and libgit2's socket inheritance on macOS (see Future Ideas) matters once the dispatcher starts child processes while network work runs.
- A view of the factory in the desktop app, a remote view of the dispatcher, or a web app.
- Planning fields other than `priority`. An estimate, labels, deferral until a date and a due date wait for the automatic ticket planning design.
- Messaging between agents, or an MCP server, both rejected in the 2026-10-07 review. Agents communicate only through ticket fields, statuses and comments.

## How it works

1. A person puts a ticket in a queue by setting its `queue` field, and may give it a `priority` and an `assignee`.
2. The dispatcher, on one machine, finds tickets that match its agents' filters across the repos they serve, and hands each one to a free worker.
3. The worker runs the agent's harness (Claude Code, Codex, OpenCode or another) in a sandbox, on its clone of the ticket's repo, with the agent's prompt and the ticket ID.
4. The agent works through the Manyhands CLI like anyone else: it saves the ticket, changes its status and adds comments. It holds no key, so its work stays local.
5. After the run, the dispatcher reads the ticket's new status, checks the agent's commits against what that agent may set, and publishes them.
6. The new status wakes the next agent, such as a reviewer, or nobody when it is a person's turn. A person reads the reviewer's notes and evidence and sets `merge_approved`, and a closer finishes the ticket.

## Concepts

- **Queue.** A named stream of work: a name, plus the repos that use it. A ticket is in at most one queue, through its `queue` field. A queue is not a query. Queues with the same name in several repos are one queue, so a queue is one to many with repos.
- **Agent.** A named role with duties: a ticket filter (the queues and statuses it serves), a prompt template, a harness and model, and the statuses it may set *(proposed)*. Agents and queues are mostly decoupled: an agent's filter names the queues it serves.
- **Worker.** One running instance of an agent on this machine: one sandbox, one identity, one ticket at a time, serving every repo the agent's definitions cover, so an agent is one to many with repos too. A local count runs several workers of one agent at once (`implementer-1`, `implementer-2`). Capacity is a local choice and is never committed.
- **Workflow.** The statuses the factory understands, the statuses and fields reserved for a person, the queues and their owners, and the dispatcher actions attached to statuses. It is configuration: Manyhands has no built-in workflow. Which agent a status wakes is not stated in the workflow: each agent's filter says which statuses it takes, so that is said in one place only *(proposed)*.
- **Dispatcher.** The trusted process that runs the factory on one machine. It holds the publishing key, starts and watches the workers, hands out tickets and publishes all agent work.
- **Hub repository.** A "meta" repo, like a handbook or portal, that holds the shared definitions for several repos. Any repo can hold definitions for itself; a hub's definitions also serve the repos they name.

## Ticket fields

Three new official, optional ticket fields ship in this wave, in one amendment to the canonical schema RFC. Each gets its field in the `ticket create` and `ticket save` input, a column in the index and a `ticket list` filter.

- `queue`: the queue the ticket is in, at most one. Setting it is the deliberate act that lets agents work on a ticket, and clearing it takes the ticket out of the factory. Reserved for people.
- `priority`: a whole number where a smaller number is more urgent, `0` first, as in P0 and P1 *(proposed)*. Beads uses the same convention. Automatic ticket planning needs it too.
- `assignee`: the person whose move it is (next actions, handoffs), separate from the queue and from the worker that holds the ticket. One per ticket, written as an identity, `Name <email>`, like `created_by` and `closed_by` *(proposed)*. Reserved for people.

*(Proposed)* The dispatcher also records which worker holds a ticket and since when, in a field of its own, and publishes it, so collaborators can see who is working on what. It is information, not a lock, and it never overwrites `assignee`.

Status stays free text, as the canonical schema RFC says; the workflow gives it meaning.

## This project's workflow

This is the workflow this project will configure. It could ship as an example to copy. The last column is what this project's agent filters will say.

| Status | Who sets it | What it wakes |
| --- | --- | --- |
| `open` (with a queue) | a person | an implementer |
| `implementing` | the implementer | the same implementer, to resume |
| `waiting` | the implementer, when it needs a person | the implementer, once a person comments |
| `review_ready` | the implementer | a reviewer |
| `changes_requested` | the reviewer, or the closer when a final check fails *(proposed)* | the implementer |
| `review_passed` | the reviewer | nobody: a person's turn |
| `merge_approved` | a person only | a closer |
| `merge_ready` *(proposed, name to be settled)* | the closer, when the final checks pass | the dispatcher's close action |

- A passed review comes back to a person, who reads the reviewer's notes and evidence and sets `merge_approved`. A closer agent then coordinates the final checks, the merge and the ticket's closure.
- `merge_approved` approves the branch as it stood at the commit that set it. The dispatcher knows a person made that commit, because it arrived from the remote rather than through the dispatcher. After it, the closer may add only a clean merge of main; any other new commit voids the approval. In this wave anyone who can push to the repo can approve.
- Closure is still `closed_at`, not a status. "Blocked" is still worked out from `deps`, and a blocked ticket is not taken.
- This replaces today's arrangement, in which the implementer reviews its own work with a reviewer subagent and approval is a person's comment.
- *(Proposed)* The reviewer leaves its notes and evidence (what it checked, which tests ran and their results) as one ticket comment, which is what the person reads before approving.
- *(Proposed)* The closer merges the latest main into the ticket branch and runs the final checks. If they pass, it sets `merge_ready` and the dispatcher closes the ticket. If a check fails or a conflict needs resolving, it leaves a note and sets `changes_requested`. The approval is then void, because the code will change after the person approved it, so the ticket goes through review and approval again. A clean merge of main with passing checks needs no fresh approval.
- *(Proposed)* When the factory hands a ticket to a person (`waiting`, `review_passed`, or stuck), it notifies the ticket's assignee, or the queue's owner named in the workflow when nobody is assigned.

## Definitions and approval

The definitions are configuration files, committed in the repo they belong to:

```
.manyhands/factory/workflow.toml        queues and their owners, statuses and fields reserved for a person, dispatcher actions
.manyhands/factory/agents/reviewer.md   front matter: filter, statuses it may set, harness, model, other repos it serves
                                        body: the prompt template
```

- CLI verbs (`queue add`, `agent add`, `agent save`) change them, committing to main. The factory runs only in direct repos in this wave, hubs included. When pull-request repos come in, definition changes there should go on an ordinary branch for a pull request, not the setup branch that `remote select` uses, because while a setup is pending, closes and promotes refuse (pull-request mode RFC, decision 19).
- Only what is on main is live. The index picks up changes at every poll, so there is no separate import step, whether a repo was just added or changes were just pulled.
- The dispatcher runs a definition only at a version approved on this machine, the way a host fingerprint is approved. A pulled change to a prompt, a harness, a command or the workflow pauses the agents it affects and notifies the person until they approve it. Approvals are local and never committed.
- *(Proposed)* A definition serves the repo it lives in, and may list other repos it also serves, by remote URL, which the dispatcher maps to the clones registered on this machine. That one mechanism covers a single repo and a hub alike. A repo covered by two definitions of the same agent name is a conflict: that agent pauses for that repo and the person is told.
- *(Proposed)* The workflow that governs a ticket comes from the same place as the definitions that cover the ticket's repo: the repo's own, or the hub's that serves it. Two workflows covering one repo is a conflict, handled like two definitions of one agent name.
- *(Proposed)* Local approval covers the definitions only. A collaborator's change to the repo's own content (AGENTS.md, skills, build scripts) reaches agents without approval, as it reaches the people who work in the repo. The sandbox, which holds no publishing key, and the dispatcher's guard bound what an agent can do with it.
- *(Proposed)* Repo-specific instructions stay in each repo's own agent instructions (its AGENTS.md and skills), which the harness reads in that repo's clone. Prompt templates must not assume them, so a hub's prompts can stay generic.
- Settings that belong to the machine are local and never committed: which agents run here and how many workers each has, sandbox paths, cache paths, harness logins and the dispatcher's safety settings.
- The exact keys and file formats are left to the RFC.

## The dispatcher

The dispatcher is a Rust replacement for the script's driver. It and the worker loops it starts are trusted code that runs outside any sandbox and can use the publishing key; only the agent's harness runs in a sandbox.

- **Publishing** *(proposed)*. The dispatcher keeps its own clone of each repo, outside any sandbox, with the publication remote and the key. Worker clones have no publication remote, so an agent's saves and comments are saved cleanly with publication pending (`no_publication_remote`), instead of leaving a blocked synchronization behind. Before a run the dispatcher polls its own clone and brings the worker's clone up to date from it. After a run it fetches the ticket's branch, and the branches of any new tickets the agent created, from the worker's clone into its own, checks them, and publishes from there. An agent may publish only its assigned ticket's branch and new tickets it creates; never other existing tickets, documents or main. New tickets are inert, because `queue` is reserved for people: nothing runs on them until a person puts them in a queue. Nothing in the sandbox (the worker's data directory, its host pins, its unfinished operations, its remote settings) can change what the dispatcher publishes, or where.

- **Starting and stopping.** It starts each worker's loop, watches them, restarts one that dies, and shuts down in order on a stop command.
- **Before a run.** It brings the worker's clones up to date from its own (the agent cannot poll, since it has no key), finds the worker's next ticket (see "Choosing work"), prepares the ticket's worktree, and runs the harness in the sandbox with the agent's prompt template filled in with the ticket ID.
- **After a run.** It reads the ticket's status and comments from the worker's clone; there is no "last line" protocol. It checks every new commit on the branch, not only checkpoints, since an implementer's code changes are plain Git commits and an agent can edit files under `.manyhands/` by hand. It refuses to publish any commit that sets a status the agent may not set, or a status or field reserved for a person, and flags the ticket *(proposed)*. Otherwise it publishes them.
- **Dispatcher actions.** Steps that need the key are dispatcher actions that the workflow attaches to a status an agent sets, never things an agent does itself *(proposed)*. They are a fixed set built into Manyhands (close, notify), not commands a workflow defines, so nothing a pulled workflow change says can run with the key *(proposed)*. The close action runs `ticket close`, which in a direct repo merges into main and publishes. Before closing, the dispatcher checks that the approval still holds: no commit since `merge_approved` other than the closer's clean merge of main.
- **Conflicts** *(proposed)*. When publishing meets a conflict, for example because a person edited the ticket during the run, the dispatcher parks the ticket and notifies the person, as Manyhands leaves conflicts to people. Other tickets carry on.
- **Safety rails,** all local settings: a run timeout (3 hours by default), a maximum number of runs per ticket (15), "stuck" after two runs that made no commit or ended without a result, rate-limit backoff, a stop command in place of the STOP file, and notifications through a configurable command. Run state (runs, stalls, last result) lives in the dispatcher's local store, not in git. A stuck ticket is shown to the person and cleared with a reset command.
- **Status.** A simple terminal view shows each worker, the ticket it is working on and runtime statistics, such as how long it has been running.

## Workers and their environments

Each worker gets its own:

- sandbox (bubblewrap) with a read-only home, in which credentials, the SSH agent, the owner's checkout and the owner's harness logins are hidden, as the script does today;
- Manyhands data directory (the dispatcher sets `MANYHANDS_DATA_DIR`), in which its clones are registered;
- clone of each repo it serves;
- commit identity: the worker's name and a `noreply` email, so the existing rule that tells agents' comments from people's keeps working. It has no key, no SSH agent and no forge credential; the harness's own model login is the only credential in the sandbox;
- harness and model, from the agent's definition. Claude, Codex and OpenCode are built in, with a custom command template for any other harness *(proposed)*. Each harness runs under the factory's own login, not the owner's.

Agents write through the Manyhands CLI like anyone else (`ticket save`, `comment add`). Their writes are saved locally, and since the worker's clone has no publication remote, publication stays pending until the dispatcher publishes them. This retires the script's loop mode, in which agents edit canonical files by hand.

A clone per worker per repo costs a cold build and a build directory each. Package and Nix caches are shared across all workers, as the script already does, but build output is not, since concurrent builds in one target directory block each other. Cache paths are local settings, because the feature is not specific to Rust. Measure before optimising further.

## Choosing work

Filters are structured, not a language:

- equality and "any of" on the official fields (`queue`, status, type, project, team, `assignee`), readiness, and equality on custom front-matter keys;
- two conditions that are not fields, which the script already uses: "a person has commented since this agent last did" and "the branch has commits newer than the last review".

The same filters become available to `ticket list` and to other tools that read the index.

A free worker takes the next ticket in this order, in one order across all the queues and repos it serves *(proposed for several queues)*:

1. the ticket it already has in progress;
2. only tickets whose dependencies are closed;
3. tickets with a priority before tickets without one, the most urgent first;
4. ties oldest first, by creation time, which the ticket's ID records *(proposed)*.

## Commands (sketch)

Names are a sketch; the CLI RFC settles them.

```
manyhands-cli queue add --name <name>          # a queue in this repo's definitions
manyhands-cli agent add --name <name> ...      # an agent definition; agent save changes it
manyhands-cli agent approve --name <name>      # approve a pulled change on this machine
manyhands-cli ticket save --id <id> ...        # queue, priority and assignee are ticket fields
manyhands-cli queue bootstrap                  # set up each worker's environment
manyhands-cli queue dispatch                   # run the dispatcher
manyhands-cli queue run agent --name <worker>  # one worker's loop; the dispatcher starts it
```

Also needed:

- view a queue, with its tickets and their statuses;
- list agents and workers, and what each is working on;
- stop the dispatcher;
- reset a stuck ticket.

## Desktop

The ticket sheet gains `queue`, `priority` and `assignee`, edited like Project and Team, with suggestions (assignee suggests known identities), and the ticket list gains queue and assignee filters. Nothing else of the factory appears in the desktop in this wave. Status is already editable there, so a person can set `merge_approved` without a change. Without this, the three keys would disappear from the desktop's details view once they become official fields.

## Later

- A remote view of the dispatcher, and a web server that shows its status (replicating the terminal view). This is probably preferable to anything in the desktop app.
- Several dispatchers on several machines. That needs a claim between machines: publish the claim, first push wins, with a lease that expires.
- macOS: another sandbox, and either the libgit2 fix or the child-process mitigation in Future Ideas.
- Planning fields beyond priority, with the automatic ticket planning design.
- Pull-request repos, with the forge merge as the approval: the workflow there skips `merge_approved`, the closer runs its checks, the dispatcher publishes the branch and records the link, and the person opens and merges the pull request. The next poll sees the merge.
- Signed commits and approver lists, partly in place of pull requests and as part of a broader set of governance features. Until then, anyone who can push can approve.

## Earlier decisions this touches

- The [ticket relationships and short codes RFC](../RFC/ticket-relationships-and-short-codes.md), approved 2026-10-07 after the ticket-rs and Beads review, deferred "a priority field and priority ordering of ready work" and "assignee and claiming" to the PRD roadmap (Ticket Graph And Workflow Enhancements). Decisions 8 and 9 bring both into this wave. Its ready and plan queries order ties by ULID; priority adds an ordering ahead of that.
- The same review rejected messaging between agents, an MCP server and gates on external conditions. This design keeps to that.
- PRD 0.5 (2026-10-05) removed resident CLI operation from the MVP and left "Server-Side Change Watching and Automation" as a possible future PRD. The dispatcher is a resident CLI process, so the PRD for this work brings that into scope, at least for automation on one machine.
- The canonical schema RFC makes status free text with no controlled vocabulary. This design keeps it so: the workflow's statuses are configuration.
- Beads has one `assignee` for people and agents alike, and an agent claims a ticket by setting it, with `in_progress`, in one atomic step. This design keeps the person and the worker apart, and the dispatcher plays the part Beads calls the orchestrator, which assigns work, so no atomic claim is needed. ticket-rs has an integer `priority` too, but orders work mainly by importance computed from the dependency graph, which the relationships RFC deferred.

## Decision record

All made by the owner on 2026-12-04.

1. **One machine runs the factory.** One dispatcher hands out all the work, so two of its agents never take the same ticket and no lock between machines is needed. Definitions are shared; which agents run on a machine is a local setting, so a collaborator who pulls them runs nothing until they choose to.
2. **A ticket joins a queue through a `queue` field, one queue at most.** Assignment is a deliberate act: nothing runs on a ticket until a person puts it in a queue, and an unrelated edit can never move a ticket into automated work. It also keeps merging same-named queues across repos simple.
3. **This project's workflow,** as in the table above: a passed review comes back to a person, who sets `merge_approved`, and a closer agent then coordinates the final checks, the merge and the closure.
4. **Agents, duties and the workflow are configuration, and the feature is optional,** so that others can use it with their own agents and workflow.
5. **The dispatcher holds the publishing key; agents hold none.** The guards hold only if every change an agent makes passes through the dispatcher before it reaches the remote.
6. **Definitions are configuration files on main, run only at a version approved locally.** They are configuration, not work, and Manyhands already has a way to change configuration in both repo modes. Local approval keeps a collaborator's commit from changing what runs unattended on this machine.
7. **An agent is a worker on this machine, with a local count, serving many repos; shared configuration lives in a hub repo.** An agent's name and identity never change because another repo adds an agent, and capacity stays a deliberate local choice. The factory must process tickets across repos.
8. **An optional `priority` field orders the work, and it is the only planning field in this wave.** The factory needs an order; other planning fields wait for the planning design, which decides how they would be used.
9. **An `assignee` field names a person,** separate from the queue and from the worker. The factory hands tickets back to people and needs someone to hand them to.
10. **The desktop shows and edits the three new fields.** The person who sets them should be able to do it where they read the ticket, and without the change the fields would disappear from view.
11. **The review proposals, approved together:** an environment per worker; agents use the CLI and the dispatcher publishes; structured filters; the script's safety rails as local settings; closing through `ticket close` (in direct repos only, see decision 13); a clone per worker per repo with shared package caches; the result read from the ticket; Linux only in this wave.
12. **`merge_approved` approves the branch as it stood at the commit that set it, and anyone who can push can approve in this wave.** The closer may add only a clean merge of main; any other new commit voids the approval. Signed commits and approver lists are wanted later, partly in place of pull requests and as part of a broader set of governance features.
13. **Direct repos only in this wave.** Manyhands has no forge API, so in a pull-request repo the dispatcher could neither open nor watch the pull request, and the forge merge would be a second approval. The owner's pull-request repos keep their tickets elsewhere for now.
14. **An agent may publish its assigned ticket and new tickets it creates, nothing else.** Discovered work becomes real tickets at once, and they stay inert until a person queues them.

## Not yet agreed

Suggestions made along the way, marked *(proposed)* above:

1. The dispatcher records and publishes which worker holds a ticket, in a field of its own.
2. The reviewer leaves its notes and evidence as one ticket comment.
3. The closer's path: merge main, run the final checks, then `merge_ready` and the dispatcher's close; on a failure `changes_requested`, which voids the approval; a clean merge of main needs no fresh approval.
4. Steps that need the key are dispatcher actions attached to a status (here `merge_ready`, a name still to settle).
5. The guard: an agent's definition lists the statuses it may set, and the dispatcher refuses to publish a commit that sets any other status, or a status or field reserved for a person.
6. Harnesses: Claude, Codex and OpenCode built in, plus a custom command template.
7. The hub mechanism: a definition serves its own repo and may list others by remote URL; two definitions of one agent name covering a repo is a conflict that pauses that agent there.
8. Repo-specific instructions stay in each repo's AGENTS.md and skills, and prompt templates do not assume them.
9. `priority` as a whole number, smaller is more urgent; ties go by creation time.
10. `assignee` as one `Name <email>` per ticket; handoffs notify the assignee, or the queue's owner.
11. Publishing from a dispatcher-owned clone of each repo; worker clones have no publication remote, and the dispatcher fetches the agent's branches from them, checks every new commit and publishes.
12. Dispatcher actions are a fixed built-in set (close, notify), never commands a workflow defines.
13. Local approval covers the definitions only; repo content reaches agents as it reaches people, bounded by the sandbox and the guard.
14. The workflow governing a ticket comes from the same place as the definitions covering its repo; two covering one repo is a conflict.
15. Which agent a status wakes is said only by agents' filters, not by the workflow.
16. A conflict at publishing parks the ticket and notifies the person; other tickets carry on.
17. A worker serving several queues takes work from all of them in one order: in progress, ready, priority, age.
