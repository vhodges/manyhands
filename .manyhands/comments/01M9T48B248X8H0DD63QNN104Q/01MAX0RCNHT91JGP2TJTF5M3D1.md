---
id: 01MAX0RCNHT91JGP2TJTF5M3D1
item_id: 01M9T48B248X8H0DD63QNN104Q
created_at: 2026-12-28T00:28:11.624483732Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Finding (the first step), no code changed yet.

**What makes the worktrees.** The dispatcher's poll (`src/factory/dispatcher.rs` `ServicePolls::poll`, `Mutation::PollOnce`) is the ordinary repository poll. In `poll_after_fetch_into` (`src/repository/remote/poll.rs`, about line 2418) every remote ticket and document branch that is `Present` and has no registered local worktree goes to `materialize_context_unlocked`, which makes the branch and `.manyhands/worktrees/<id>` (about line 798). That is the same code a person's clone runs. Nothing in the factory asks for it, and the factory's own code never creates or reads a worktree in the factory clone: workers get their own clone and worktree in their sandbox (`Shape::Prepare`).

**Why I stop.** Option 2 needs a mechanism the owner has not chosen, and each way changes a contract:

1. A poll that does not materialize: a new field on `PollOnceInput` (the `poll once` request, its binding and replay fingerprint, the CLI and desktop callers), or a repository-level setting that the factory's setup writes in its clone. Either changes what `poll once` promises.

2. Where the dispatcher's ticket reads come from when no context exists (`ticket show`, `comment list` and the item reads report context problems for an observed branch with no worktree; see `docs/plans/2026-12-27-item-reads-report-context-problems-design.md`, which is in flight).

3. The run-time step: which code makes a ticket's worktree when a run first takes it (and for a park or clear), and whether it reuses `materialize_context_unlocked`.

Questions for the owner:

- Q1: for the non-materializing poll, a field on `PollOnceInput` (the factory passes it) or a setting of the factory's clone?

- Q2: should the factory's reads of an observed branch with no worktree read the branch's tree directly, or should the dispatcher call a materialize step before reading a ticket it is about to take?

- Q3: should this ticket wait for the item-reads design above to land?

— implementer, Hopper