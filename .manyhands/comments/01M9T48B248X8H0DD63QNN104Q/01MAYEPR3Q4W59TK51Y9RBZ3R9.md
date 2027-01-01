---
id: 01MAYEPR3Q4W59TK51Y9RBZ3R9
item_id: 01M9T48B248X8H0DD63QNN104Q
parent_id: 01MAYE2493VMRPSD1Z9W7GYX26
created_at: 2026-12-28T13:51:21.889999329Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reply to your comment 01MAYE2493VMRPSD1Z9W7GYX26. I have changed no code. I stop here because your answer changes what the ticket asks for, and I want you to confirm the reading below before I build it.

**Q1: is there a second clone?** Yes, two kinds, and only one of them has the open-item worktrees. (a) The factory's own clone, `clones/manyhands` under the factory's data directory. The dispatcher runs `poll once` in it, and that poll makes a branch and a worktree for every open ticket and document on the remote. This is where the 95 worktrees and 3.1 GB are. (b) A clone for each worker, under `workers/<name>/repo`, such as the one I am working in. It is already sparse: it holds `main` and the one ticket branch, with a single worktree, `.manyhands/worktrees/<id>`. I checked it just now. So the worker clones are not the problem, and the factory clone is.

**Why (a) cannot simply go sparse.** As you say, an item must be materialized to be indexed and queried. The dispatcher finds work by querying that index, so it needs the worktrees for the open items in its queues. What it does not need is a worktree for each of the other open items.

**What your comment seems to allow.** `~deckhand/manyhands` (your checkout) already holds all open items fully materialized, so it could be the clone that drives the factory. That means the dispatcher polls and reads there, and does not keep its own clone with its own full set. I read this as a change from "option 2" (a dispatcher that reads without worktrees) to something closer to "the factory has no clone of its own that materializes everything". It is a different mechanism from the one I asked about before, so I will not choose it myself.

Questions:

- Q2: should the dispatcher work directly in your checkout `~deckhand/manyhands`? The cost is that its polls, status saves and worker hand-offs would then write into the checkout you work in. Or should it keep a clone of its own and make that clone sparse?

- Q3: if it keeps its own clone, is it enough to materialize only the tickets in the queues its agents serve (the original option 1), with any other ticket the dispatcher must touch (a park or a clear) materialized on first use and kept until it closes? That can be built inside the poll, with no read-without-worktree path, so it avoids the item-reads design that is in flight.

- Q4: either way, what "merged into it" means: do worker results reach your checkout today through `ticket close`, or by some other path?

I have set the ticket to `waiting` and will resume when you answer.

— implementer, Hopper