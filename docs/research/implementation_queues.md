---
id: 01M7ZBC57ZWK73V9Q9RQTNS76E
title: Implementation Queues
manyhands_managed: true
manyhands_kind: document
---
# Implementation Queues

These form the foundation for a set of features to implment the autonomous software factory pattern (basically a fancy RalphLoop).

There is an existing script (`scripts/ticket-loop`) that does this in a rudimentary way today for Manyhands but I feel it should be a first class feature of the software.

## Basic Traits

- Multiple queues
- Multiple agents
- Queues are named
- Agents are named
- Agents have a ticket query/filter (for finding tickets to work on)
- Multiple implementers and other kinds of agents (reviewers, etc) 
- queues and agents decoupled from queues mostly.
- Tickets are assigned to a queue (a new field on a ticket)
- Implementers have a query/filter for tickets by default for tickets for their queue. Note: An implementer might have a different query/filter eg ticket status == review_ready to trigger code reviews, or ticket_status == merge_approved to trigger a ticket close (poor mans merge queue with HITL approvals).
- Queues and agents are per repo but operate across repos:
    - Agents with the same name across repos are merged,  
        - if they are two different query/filters
            - treate them as separate add unique
            - appending (or prepending) an identifier to the name (repo name?)
    - Queue names are similarly merged, it needs to keep track of which repos are using which queues so that when querying for tickets it can work across all repos with that queue name.
    - Agents and Queuers are managed by manyhands and commited in git.
    - This only needs to be supported (for now at least) by the cli and only on Linux (MacOS support if it's 'free')

## How I see it working in a few steps

```
manyhands-cli queue add --name  <name> --query <query> 
# Adds a named queue that will filter tickets by query
```
...
```
# Sets up the execution envs
# one per queue
manyhands-cli queue bootstrap 
```

```
#Run the dispatcher
manyhands-cli queue dispatch
```

```
#Run the agent loop for a single agent
#Run by the dispatcher
manyhands-cli queue run agent --name <agentname>
```

We'll probably need to 'auto import' agent and queue settings when:

- Adding a new repo
- Pulling down changes from one
- etc

In other words, add creates the settings files that get checked in (and adds them to the db) but you wouldn't use add to add them to the db (maybe an import command, but I have a strong preference to do it during a poll-once)

Other Commands/verbs to consider adding:

- View queues by name with a list of tickets and status for each
- Add ticket to queue
- List agents and what they are working on
- The dispatcher should have a simple stastus TUI that shows each agent and the ticket they are workking on, ideally with some runtime stats (how long it's been running, etc)

## Agents

Agents are 1 to many to repos

## Queues

Queues are 1 to many to repos

## The Excution Environment

Each agent loop gets it's own:

- Clone(s)
- Manyhands data directory (the dispatcher sets `MANYHANDS_DATA_DIR` for each agent loop)
- Isolated/sandboxed execution environment.
- identity eg when setting up the environment, it should set an identity up for each one based on the name of the agent.  They can all share a single github key.

## The dispatcher

The dispatcher is responsibe for running the set agent loops, it monitors them, restarts them if needed and orchestrates orderly shutdown, etc.

## The agent loop

Rewrite the shell script as Rust code.  The issued prompt should come from configuration of the agent.

It should do the equivalent to a poll once at the top of each loop to pull in new tickets, comments and changes.

It should find an ticket to work on using the filter/query configured for the agent and the ticket workflow state machine.

It should shell out to dispatch the agent with the configured prompt template with ticket id.

Which harness and which model to use should be configurable per agent.

## Desktop App

No changes (but a remote view of the dispatcher might be a future consideration)

## Web App

Also for later but a web server showing the status (replicating the TUI) of the dispatcher (this is probably preferable to anything we might do in the desktop app).

## Decisions

Decisions made while working this out, each with its reason. Anything marked *Proposal* is a suggestion that has not been agreed yet. Where a decision and the text above disagree, the decision wins.

1. **One machine runs the factory** (2026-12-04). A single dispatcher on one machine runs every agent loop for the repos it serves. Agent and queue definitions are committed and shared, but running them is not: which agents run on a machine is a local setting that is never committed, so a collaborator who pulls the definitions runs nothing until they choose to. Because one dispatcher hands out all the work, two of its agents never take the same ticket, and no lock between machines is needed. Several dispatchers working the same queues is out of scope for now. *Proposal:* the dispatcher still records on the ticket which agent has it and since when, and publishes that, so collaborators (and a later web view) can see who is working on what. It is information, not a lock.
2. **A ticket joins a queue through a `queue` field, one queue at most** (2026-12-04). A person puts a ticket in a queue by saving its `queue` field and takes it out by clearing the field; "add ticket to queue" is that save. A queue is not a query: it is a name plus the repos that use it, so `queue add` takes no `--query`. Agents select work by queue and status, for example `queue = core` and `status = review_ready`. Reason: assignment is a deliberate act, so nothing runs on a ticket until a person has put it in a queue, and an unrelated edit can never move a ticket into automated work. It also keeps merging same-named queues across repos simple. Consequence: `queue` becomes an official, optional ticket field. That means an amendment to the canonical schema RFC, a field in the `ticket create` and `ticket save` input, a column in the index, and a `ticket list --queue` filter.
3. **This project's ticket workflow** (2026-12-04). It is configuration, not built into Manyhands (decision 4); this is the workflow this project will configure:

| Status | Who sets it | What it wakes |
| --- | --- | --- |
| `open` (with a queue) | a person | an implementer |
| `implementing` | the implementer | the same implementer, to resume |
| `waiting` | the implementer, when it needs a person | the implementer, once a person comments |
| `review_ready` | the implementer | a reviewer |
| `changes_requested` | the reviewer | the implementer |
| `review_passed` | the reviewer | nobody: a person's turn |
| `merge_approved` | a person only | a closer |

A passed review comes back to a person, who reads the reviewer's notes and evidence and sets `merge_approved`. A closer agent then coordinates the final checks, the merge and the ticket's closure. Closure is still `closed_at`, not a status, and "blocked" is still worked out from `deps`, not stored. This replaces today's arrangement, in which the implementer reviews its own work with a reviewer subagent and approval is a person's comment.

*Proposal:* the reviewer leaves its notes and evidence (what it checked, which tests ran and their results) as one ticket comment, which is what the person reads before approving.

*Proposal:* agents cannot approve their own work. The dispatcher publishes every agent's commits, and before it does, it refuses any commit that sets a status or field the configuration reserves for a person (here `merge_approved` and `queue`), and flags the ticket for a person. Only a person's changes reach the remote without passing through the dispatcher. This depends on agents holding no publishing key (open question 2).

*Proposal:* the closer merges the latest main into the ticket branch and runs the final checks. If they pass, the ticket is closed; in a direct repository `ticket close` merges into main and publishes. If a check fails or a conflict needs resolving, the closer leaves a note and sets `changes_requested`. The approval is then void, because the code will change after the person approved it, so the ticket goes through review and the person's approval again. A clean merge of main with passing checks needs no fresh approval.

4. **Agents, duties and the workflow are configuration, and the whole feature is optional** (2026-12-04). Others should be able to use the factory with their own agents and their own workflow. Manyhands builds in the machinery (queues, the dispatcher, agent loops, sandboxes, the guard and publishing) but no particular workflow: the statuses, which agent each one wakes, each agent's duties, prompt, harness and model, and which statuses and fields only a person may set all come from the definitions. Decision 3 is this project's configuration, and could ship as an example to copy. A repository with no definitions works exactly as it does today.

*Proposal:* an agent definition holds its name, its ticket filter (queue and statuses), its prompt template, its harness and model, and the statuses it may set; the dispatcher refuses to publish an agent's commit that sets any other status, which generalises the guard in decision 3. A workflow definition names the statuses and fields reserved for a person.

*Proposal:* steps that need the publishing key, such as publishing and `ticket close`, are dispatcher actions that the configuration attaches to a status an agent sets (for example "when the closer sets `merge_ready`, close the ticket"), never things an agent does itself.

*Proposal:* the harness is configurable: the three the script supports (claude, codex, opencode) built in, plus a custom command template for any other. Machine-specific settings (sandbox hidden and writable paths, harness logins, which agents run here) are local and never committed. Prompt templates live in the definitions and must not assume this repository's own skills.

5. **The dispatcher holds the publishing key; agents hold none** (2026-12-04). One key, held by the dispatcher outside the sandboxes, publishes for every agent: the dispatcher pushes each agent's commits and performs the steps that need the key, such as `ticket close`. Inside its sandbox an agent has no key, no SSH agent and no forge credential, as with the current script. Each agent's identity is only a commit name and a `noreply` email, so the existing rule that tells an agent's comments from a person's keeps working. Reason: the guards in decisions 3 and 4 hold only if every change an agent makes passes through the dispatcher before it reaches the remote.

6. **Definitions are configuration files on main, and run only at a version approved locally** (2026-12-04). The definitions live under `.manyhands/factory/`: a `workflow.toml` with the queues, the statuses and fields reserved for a person, and the dispatcher actions; and one Markdown file per agent in `agents/`, whose front matter holds its filter, the statuses it may set, its harness and its model, and whose body is its prompt template. CLI verbs (`agent add`, `agent save`, `queue add`) change them: in a direct repository they commit to main, and in a pull-request repository they go through a setup branch and pull request, as `remote select` already does. Only what is on main is live, and the index picks up changes at every poll, so there is no separate import step. The dispatcher runs a definition only at a version approved on this machine, as a host fingerprint is approved: a pulled change to a prompt, harness, command or the workflow pauses the agents it affects and notifies the person until they approve it. Approvals are local and never committed. Reason: definitions are configuration, not work, and Manyhands already has a way to change configuration in both repository modes; local approval keeps a collaborator's commit from changing what runs unattended on this machine. The exact keys and file format are left to the RFC.

7. **An agent is a worker on this machine, and the factory works across repos** (2026-12-04). One agent name is one worker: one sandbox, one identity, one ticket at a time, serving every repo its definitions cover, and using for each ticket the definition that covers that ticket's repo. A local count runs several workers of one agent at once (`implementer-1`, `implementer-2`, each with its own environment); capacity is a local choice and never committed. This replaces the renaming rule in "Basic Traits". The factory must be able to process tickets across repos. Shared configuration for several repos is expected to live in a hub repository (a "meta" repo, like a handbook or portal) whose definitions serve the other repos, so that one repo's definitions affecting another repo is deliberate and visible.

*Proposal:* one mechanism covers a single repo and a hub alike. A definition serves the repo it lives in, and may list other repos it also serves, by remote URL, which the dispatcher maps to the clones registered on this machine. A repo covered by two definitions of the same agent name is a conflict: that agent pauses for that repo and the person is told. Repo-specific instructions stay in each repo's own agent instructions (its AGENTS.md and skills), which the harness reads in that repo's clone, so a hub's prompts can stay generic. Local approval (decision 6) covers a hub's changes like any other.

8. **A free worker takes tickets by an optional `priority` field, then oldest first** (2026-12-04). A worker first finishes the ticket it has in progress, and takes only tickets whose dependencies are closed. Among the rest, within a queue and across the repos it serves, tickets with a priority come before tickets without one, the most urgent first, and ties go oldest first. `priority` is a new official, optional ticket field, shipped in this wave; automatic ticket planning needs priority anyway. It is the only planning field in this wave: an estimate, labels, deferral until a date and a due date wait for the automatic planning design, which decides how they would be used. Who may set it is configuration (decision 4), since a planning agent may need to. *Proposal:* a whole number where a smaller number is more urgent (`0` first, as in P0 and P1); "oldest" means the ticket's creation time, which its ID records. Beads uses the same convention (`bd create -p 0` makes a P0). ticket-rs has an integer `priority` too, but orders work mainly by importance computed from the dependency graph (PageRank), which the relationships RFC deferred.
9. **Tickets can be assigned to a person** (2026-12-04). This is separate from a queue: `assignee` names the person whose move it is (next actions, handoffs), and ships in this wave. The three new ticket fields, `queue`, `priority` and `assignee`, make one amendment to the canonical schema RFC, each with its input field, index column and filter. *Proposal:* one assignee per ticket, written as an identity (`Name <email>`, as `created_by` and `closed_by` are). When the factory hands a ticket back to a person (`waiting`, `review_passed`, or stuck), it notifies the assignee, or the queue's owner named in the workflow when nobody is assigned. In this project's workflow `assignee` is reserved for people. The dispatcher's record of which worker holds a ticket (decision 1) stays a separate field, so "which agent is working on it" and "whose move is it next" never overwrite each other. This differs from Beads on purpose: Beads has one `assignee` for people and agents alike, and an agent claims a ticket by setting it, with `in_progress`, in one atomic step. Here the dispatcher plays the part Beads calls the orchestrator, which assigns work, so no atomic claim is needed (decision 1).

10. **The desktop shows and edits the three new fields** (2026-12-04). The ticket sheet gains `queue`, `priority` and `assignee`, edited like Project and Team, with suggestions (assignee suggests known identities), and the ticket list gains queue and assignee filters. Nothing else of the factory appears in the desktop in this wave. Status is already editable there, so a person can set `merge_approved` without a change. This replaces "Desktop App: No changes" above.

## Earlier decisions this touches

- The [ticket relationships and short codes RFC](../RFC/ticket-relationships-and-short-codes.md), approved 2026-10-07 after the ticket-rs and Beads review, deferred "a priority field and priority ordering of ready work" and "assignee and claiming" to the PRD roadmap (Ticket Graph And Workflow Enhancements). Decisions 8 and 9 bring both into this wave. Its ready and plan queries order ties by ULID; priority adds an ordering ahead of that.
- The same review rejected messaging between agents, an MCP server and gates on external conditions. This design keeps to that: agents communicate only through ticket fields, statuses and comments.
- PRD 0.5 (2026-10-05) removed resident CLI operation from the MVP and left "Server-Side Change Watching and Automation" as a possible future PRD. The dispatcher is a resident CLI process, so the PRD for this work brings that into scope, at least for automation on one machine.
- The canonical schema RFC makes status free text with no controlled vocabulary. Decision 4 keeps it so: the workflow's statuses are configuration.

## Proposals awaiting review

Raised in review on 2026-12-04. Each is a suggested answer, not yet agreed. No other question is open.

1. Execution environment. *Proposal:* one per worker, not per queue: a sandbox, a Manyhands data directory, a commit identity, and one clone of each repo the worker serves. The `queue bootstrap` comment changes to match.
2. How agents write. The script's loop mode bans CLI writes because the sandbox has no key and no registration, so loop agents edit canonical files by hand. *Proposal:* register each worker's clones in its own data directory, so agents use `ticket save` and `comment add` like anyone else. Their writes are checkpoint commits only, publication stays pending, and the dispatcher publishes after its guard check (decision 5). That retires the hand-edit exception.
3. The query language. Today's ticket filters are exact matches on status, type, project, slug, readiness and closure. *Proposal:* filters stay structured, not a language: equality and "any of" on the official fields (`queue`, status, type, project, team), readiness, equality on custom front-matter keys, and the two conditions the script already uses that are not fields: "a person has commented since this agent last did" and "the branch has commits newer than the last review". The same filters become available to `ticket list` and to other tools that read the index.
4. Loop safety. *Proposal:* the script's rails become dispatcher settings, local to the machine: a run timeout (3 hours by default), a maximum number of runs per ticket (15), "stuck" after two runs that made no commit or ended without a result, rate-limit backoff, a stop command in place of the STOP file, and notifications through a configurable command. Run state (runs, stalls, last result) lives in the dispatcher's local store, not in git. A stuck ticket is shown to the person and cleared with a reset command.
5. Pull-request repositories. *Proposal:* the dispatcher's close action runs `ticket close`, which already does the right thing for the mode: in a direct repository it merges and publishes; in a pull-request repository it publishes the branch and records the pull-request link, and the merge happens on the forge. The workflow is otherwise the same. This repository is direct.
6. The cost of a clone per worker per repo. *Proposal:* accept it, and share what is safe to share: package and Nix caches across all workers (the script already does), but not build output, since concurrent builds in one target directory block each other. Cache paths are local settings, since the feature is not specific to Rust. Measure before optimising further.
7. How the loop learns a run's result. *Proposal:* after each run, the dispatcher reads the ticket's status and comments from the worker's clone. The script's "last line" protocol goes away.
8. macOS. *Proposal:* Linux only in the first version. macOS needs another sandbox, since bubblewrap is Linux-only, and either the libgit2 fix or the child-process mitigation in Future Ideas, so it is not free.
