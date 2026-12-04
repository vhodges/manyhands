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

Decisions made while working this out, each with its reason. Anything marked *Proposal* is a suggestion that has not been agreed yet.

1. **One machine runs the factory** (2026-12-04). A single dispatcher on one machine runs every agent loop for the repos it serves. Agent and queue definitions are committed and shared, but running them is not: which agents run on a machine is a local setting that is never committed, so a collaborator who pulls the definitions runs nothing until they choose to. Because one dispatcher hands out all the work, two of its agents never take the same ticket, and no lock between machines is needed. Several dispatchers working the same queues is out of scope for now. *Proposal:* the dispatcher still records on the ticket which agent has it and since when, and publishes that, so collaborators (and a later web view) can see who is working on what. It is information, not a lock.
2. **A ticket joins a queue through a `queue` field, one queue at most** (2026-12-04). A person puts a ticket in a queue by saving its `queue` field and takes it out by clearing the field; "add ticket to queue" is that save. A queue is not a query: it is a name plus the repos that use it, so `queue add` takes no `--query`. Agents select work by queue and status, for example `queue = core` and `status = review_ready`. Reason: assignment is a deliberate act, so nothing runs on a ticket until a person has put it in a queue, and an unrelated edit can never move a ticket into automated work. It also keeps merging same-named queues across repos simple. Consequence: `queue` becomes an official, optional ticket field. That means an amendment to the canonical schema RFC, a field in the `ticket create` and `ticket save` input, a column in the index, and a `ticket list --queue` filter.

## Open questions

Raised in review on 2026-12-04, roughly in order of how much the answer changes the design.

1. The ticket workflow state machine: which statuses the loop understands, which kind of agent each one wakes, what a reviewer agent leaves behind, and who may set each status and the `queue` field. Status is free text by RFC, and Manyhands cannot tell an agent's save from a person's (only comments carry `created_by`), so anything only a person should set, such as `merge_approved`, needs another guard.
2. Execution environment: one per queue (`queue bootstrap`) or one per agent loop ("The Execution Environment")? *Proposal:* one per agent loop. A queue is not an isolation boundary, and a clone per agent keeps one agent's sandbox from touching another agent's work. The `queue bootstrap` comment would change to match.
3. Credentials: the current script gives agents no GitHub credential and pushes from outside the sandbox. "They can all share a single github key" would reverse that.
4. Desktop: `queue` is now an official ticket field that people set by hand, so the desktop probably needs to show and edit it, even if it shows nothing else of the factory.
5. The query language: today's ticket filters are exact matches on status, type, project, slug, readiness and closure. Agents need at least `queue`, probably "any of" for status, and possibly conditions that are not fields, such as "a person has commented since the agent last did".
6. Priority within a queue: the script works from an ordered list and finishes work in progress before starting more.
7. Loop safety: a run timeout, a maximum number of runs per ticket, stall and stuck detection, rate-limit backoff, a stop switch and notifications, as the script has; and where that run state lives (locally, not in git).
8. Where the definitions live (paths), whether they go through the item lifecycle, how a pull-request repository (which cannot commit to main) changes them, and how a pulled change to a prompt or harness command is approved before it runs.
9. Pull-request repositories: `ticket close` there publishes the branch and gives a pull-request link instead of merging, so "`merge_approved`, then close" means different things by repository mode.
10. How agents write: the script's loop mode bans CLI writes because the sandbox has no key and no registration. Registering each agent's clone in its own data directory would let agents use `ticket save` and `comment add`, with publication pending until the dispatcher publishes from outside the sandbox.
11. The cost of a clone per agent: a cold Rust build and a `target/` directory each, unless caches are shared.
12. How the loop learns a run's result: the script parses the run's last line. Reading the ticket's status after the run is more reliable.
13. macOS: bubblewrap is Linux-only, and libgit2's socket inheritance on macOS (see Future Ideas) matters once the dispatcher starts child processes while network work runs.
