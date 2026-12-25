---
id: 01M91C19HE0264MV1QH1CP7ZJ7
title: 'Wave 07: Implementation queues'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07: Implementation queues

## Theme

`scripts/ticket-loop` runs one harness over a hand-written list of tickets, in one clone, and has the agent hand-edit Manyhands files. This Wave replaces it with an optional, configurable factory in Manyhands. People put tickets in queues and give them a priority and an assignee. Agents defined in the repository take work from those queues and run in sandboxed workers that hold no key. A dispatcher checks every run's work, publishes it, and closes a ticket only after a person has approved it. A repository without factory definitions is unchanged, apart from the new optional fields and the ready order.

Design came first. The [Implementation Queues design](../research/implementation_queues.md), agreed on 2026-12-04, became the [Implementation Queues PRD](../PRD/implementation-queues.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md), both approved by the owner on 2026-12-04 (PRD 0.2 with the owner's answers to the RFC's open questions). The implementation is eight Cycles filed from the RFC's suggested Cycles, twelve since Cycle 06 was split in two on 2026-12-07, Cycle 06b on 2026-12-08, Cycle 07 on 2026-12-09 and Cycle 08 on 2026-12-12. vh-4wqvr, whose `metadata` field Cycle 01 builds on, landed first.

Each ticket is one Cycle with its own branch and worktree, and carries `wave: "07"` and its `cycle` number as front-matter fields. Tick a ticket's last box when `ticket close` has merged it.

## Design

### vh-z9tge: Implementation queues: PRD and RFC for the agent factory

- [x] PRD approved and promoted (main `7c016c73`; 0.2 at `2bb450ec`; 0.3, Cycle 04's amendments, at `f0ad4531`; 0.4, Cycle 05's amendments, at `636be147`)
- [x] MVP PRD 0.9 changelog entry (main `1b026249`)
- [x] RFC approved and promoted (main `032c2ffc`), with the owner's answers to its three open questions (decisions 19 to 21)
- [x] Wave document and Cycle tickets filed
- [x] Reviewed and closed (merged 2026-12-04 at `b16f8e87`)

## Implementation Cycles

Filed 2026-12-04 from the approved RFC, one ticket per Cycle. Cycles 01 and 03 have no dependencies and can run side by side. Cycle 02 depends on Cycle 01, Cycle 04 on Cycle 01, Cycle 05 on Cycles 01 and 04, Cycle 06 on Cycles 03, 04 and 05, Cycle 06b on Cycle 06, Cycles 06c and 07 on Cycle 06b, Cycle 07b on Cycles 06c and 07, Cycle 08 on Cycles 02, 06b, 06c, 07 and 07b, and Cycle 08b on Cycle 08.

### Cycle 01, vh-9h0d1: Ticket fields: queue, priority, assignee and the worker record

- [x] The five keys read like the relationship keys, with a per-item problem for a bad value
- [x] The five keys owned: the `metadata` patch and `--metadata` filter refuse them
- [x] `ticket create` and `ticket save` set and clear `queue`, `priority` and `assignee`
- [x] Index columns and problem codes
- [x] Filters on `list`, `ready`, `blocked` and `plan`, repeatable as "any of"
- [x] Ready order: priority, then oldest first, everywhere (decision 21)
- [x] `ticket show` and the item schema; the schema, index, CLI contract and relationships RFC amendments; the tickets and finding-work skills
- [x] Reviewed and closed (merged 2026-12-05 at `831efe63`)

### Cycle 02, vh-s86v0: Desktop: edit and filter queue, priority and assignee

- [x] Queue, Priority and Assignee rows with suggestions; Worker and Since read-only
- [x] Queue and assignee filters in the ticket list
- [x] Drafts carry the fields (the draft-file version change shared with vh-j39te)
- [x] The owner's on-screen check
- [x] Reviewed and closed (merged 2026-12-06 at `bab19a6e`)

### Cycle 03, vh-fz92n: Local-only registrations

- [x] `repo enable --local-only` and the registry's `publication` setting
- [x] Local saves and comments with nothing pending; `publication_off` before any reservation; close and promote refuse
- [x] Materializing a ticket's worktree from a branch the clone already has
- [x] vh-0tcrp updated with what is left of it
- [x] Reviewed and closed (merged 2026-12-05 at `37b9855e`)

### Cycle 04, vh-r0fxr: Factory definitions, agent and queue commands, and definition approval

- [x] `workflow.toml` and `agents/<name>.md` parsed and validated from the published primary
- [x] Definition sets, hubs and conflicts
- [x] `agent` and `queue` commands
- [x] Definition approval by digest, and `factory approve`
- [x] Reviewed and closed (merged 2026-12-06 at `f0ad4531`)

### Cycle 05, vh-j4qek: The guard and the approval check

- [x] The guard's rules 1 to 7
- [x] The approval check's steps 1 to 5
- [x] The attack table as table-driven tests
- [x] A security-focused review of the code
- [x] Reviewed and closed (merged 2026-12-07 at `636be147`)

### Cycle 06, vh-eqzn3: The dispatcher: setup, store and choosing work

Split on 2026-12-07 by the owner's decision, made while the Cycle was planned (its decision 1): this Cycle builds the dispatcher's foundations, and Cycle 06b runs workers, checks and publishes their work, and closes tickets.

- [x] The factory directory, `factory.toml`, the store and its records, and `factory setup`
- [x] Choosing work and pausing agents
- [x] A resident `factory run` that polls, records and notifies but starts no worker, `--dry-run`, `factory stop` and `factory status`
- [x] One SSH case: setup approves the host and the first poll records
- [x] Reviewed and closed (merged 2026-12-08 at `a0905bbb`)

### Cycle 06b, vh-ydygm: The dispatcher: running, checking and publishing

Split on 2026-12-08 by the owner's decision, made while the Cycle was planned (its decision 1): this Cycle runs workers, checks and publishes their work, flags and parks tickets; Cycle 06c closes, notifies, applies the rails and clears. Cycle 07 can run alongside Cycle 06c.

- [x] The test seam for publication, the factory's synchronization, the worker record, bringing in and adoption
- [x] The store's runs, the exchange, the worker host and the fake harness
- [x] Runs in the tick: the guard, publishing, flags, parks, letting go and restart
- [x] The end-to-end library test with a fake harness
- [x] Reviewed and closed (merged 2026-12-09 at `889cc515`)

### Cycle 06c, vh-0z35y: The dispatcher: closing, notices, rails and operating commands

Planned on 2026-12-09 as one Cycle (its decision 1), with the documents the owner approved the same day (its decision 8): [Cycle 06c](../Cycles/wave-07-cycle-06c-closing-notices-and-rails.md), [design](../plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-design.md) and [plan](../plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-implementation.md). Cycle 07 merged first, so this Cycle carried the merge with it (its decisions 15 and 16).

- [x] The `close` action, with a close that stops when the ticket or the primary moved, and the `notify` action
- [x] Notices about tickets to their people, and the rails
- [x] `factory stop --now`, `factory clear`, `factory status --watch` and `--id`, and the findings carried from Cycle 06
- [x] One SSH case: the dispatcher publishes and closes
- [x] Reviewed and closed (merged 2026-12-11 at `1ea4ff19`)

### Cycle 07, vh-pwd36: Workers: sandbox, network and the host

Split on 2026-12-09 by the owner's decision, made while the Cycle was planned (its decision 1): this Cycle builds the sandbox, the network and the host that runs workers, and Cycle 07b the built-in harnesses, the harness home, `factory login` and `factory follow`. It can run alongside Cycle 06c. Its documents, approved by the owner on 2026-12-10 (its decision 21): [Cycle 07](../Cycles/wave-07-cycle-07-workers-sandbox.md), [design](../plans/2026-12-09-wave-07-cycle-07-workers-sandbox-design.md) and [plan](../plans/2026-12-09-wave-07-cycle-07-workers-sandbox-implementation.md).

- [x] The bubblewrap sandbox by allow-list, with a seccomp filter on the kernel keyring, and the pasta network with `ip` rules for the host's and the link-local addresses
- [x] The sandbox host: the worker's side in the sandbox, ending a run, and `factory run` given its host
- [x] Per-worker caches and build output; only the Nix store shared, and the Nix daemon only by opt-in for an untrusted operator
- [x] The returned pack's bounds: no deltas, and its inflated size
- [x] A custom harness, `sandbox_paths` with credentials masked, and one log per run
- [x] `factory check`'s sandbox probes; bubblewrap, passt and iproute2 in Devenv and the Build workflow
- [x] Reviewed and closed (merged 2026-12-11 at `add81c63`)

### Cycle 07b, vh-d0s9y: Workers: harnesses, harness homes and logins

Planned on 2026-12-11, with the documents the owner approved the same day (its decision 17): [Cycle 07b](../Cycles/wave-07-cycle-07b-harnesses-and-logins.md), [design](../plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-design.md) and [plan](../plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-implementation.md). The definition and key checks of `factory check` moved to Cycle 08 (its decision 6).

- [x] Harness profiles for Claude Code, Codex and OpenCode, and the rate-limit patterns
- [x] The harness home rebuilt per run, keeping only the credential file
- [x] `factory login`, by sign-in flows that need no browser on the factory's machine
- [x] `factory check`'s harness and login checks, and `factory follow`
- [x] One real harness run on a test ticket
- [x] Reviewed and closed (merged 2026-12-12 at `7528507c`)

### Cycle 08, vh-pv168: This project's factory: definitions, skills and checks

Split on 2026-12-12 by the owner's decision, made while the Cycle was planned (its decision 1): this Cycle builds and lands what this project's factory needs, since the dispatcher runs only the definitions on the published primary and workers follow the skills of the ticket branches cut from it; Cycle 08b sets the factory up, runs this project's tickets and the journeys through it, and retires the loop. Planned the same day, with the documents the owner approved (its decision 12): [Cycle 08](../Cycles/wave-07-cycle-08-project-factory.md), [design](../plans/2026-12-12-wave-07-cycle-08-project-factory-design.md) and [plan](../plans/2026-12-12-wave-07-cycle-08-project-factory-implementation.md).

- [x] `tun = true` and its `factory check` probe (withdrawn by decision 17: no sandbox that uses the network starts inside another bubblewrap sandbox, so workers skip the real-sandbox tests)
- [x] `factory check`'s key and definition checks
- [x] Worker clones without Git's own maintenance
- [x] This project's definitions
- [x] Factory mode in the working-on-a-ticket skill, the `manyhands-factory` skill, and AGENTS.md's rules for factory workers
- [x] Reviewed and closed (merged 2026-12-12 at `9bddbe1a`)

### Cycle 08b, vh-w8n63: Running this project's factory, the journeys, and retiring the ticket loop

Split from Cycle 08 on 2026-12-12 (Cycle 08's decision 1). Depends on Cycle 08.

- [x] This project's factory set up on the owner's machine under its own account, and this project's definitions approved there
- [x] The PRD's journeys with real harnesses (journey 6, the hub, deferred: Cycle 08b's decision 3)
- [ ] A hub serving two repositories: deferred to vh-wfzzd until the owner has a second repository
- [x] Cycle 07b's measurements of the real harnesses (U-2, Claude's exit status at a usage limit, not seen: carried to vh-wfzzd)
- [x] `scripts/ticket-loop` and loop mode removed (vh-yqtms, closed by the factory)
- [x] vh-0ry0a proposed for closure as superseded (RFC decision 18); the owner closed it
- [x] Reviewed and closed (merged 2026-12-15 at `23d3ed38`)

## Related tickets

- **vh-j39te** (edit other front-matter fields in the details sheet): shares the draft-file version change with Cycle 02; whichever lands second merges with the other.
- **vh-wahys** (declared fields in `config.toml`): a declared field cannot redeclare one of the five owned keys; whichever of it and Cycle 01 lands second makes sure of that.
- **vh-0tcrp** (registration without a remote or key): Cycle 03 delivers the part the factory needs.
- **vh-0ry0a** (agents under their own identities): superseded for factory agents (RFC decision 18); closed by the owner on 2026-12-14 at Cycle 08b's proposal.
- **vh-wfzzd** (`01M9QRP7TAYA36FSBQ60CECYSS`, Wave 07 follow-up: one hub serving two repositories): journey 6, Cycle 08's generic prompts and `serves`, deferred from Cycle 08b (its decision 3) until the owner has a second repository.
