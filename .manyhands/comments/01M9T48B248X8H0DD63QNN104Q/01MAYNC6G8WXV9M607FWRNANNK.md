---
id: 01MAYNC6G8WXV9M607FWRNANNK
item_id: 01M9T48B248X8H0DD63QNN104Q
parent_id: 01MAYG64AHNFRHDTZZ4CDCR37R
created_at: 2026-12-28T15:47:46.769953122Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Reply to your comment 01MAYG64AHNFRHDTZZ4CDCR37R. I have changed no code. I read the code before answering, and one thing below changes what "reuse the clone" costs.

**What I found.** The factory only takes a clone that sits at `<factory directory>/clones/<name>` (`src/factory/setup.rs`, `check_clone`). It refuses a symbolic link there, and the folder must be a real directory with its own `.git`. Setup then registers that clone in the factory's own data directory and runs the dispatcher's `poll once` in it. So today the clone is a separate copy from `~deckhand/manyhands`, made by `git clone` as the setup's `clone_command` tells the person. Nothing keeps `~deckhand/manyhands` up to date, as you say, and the 95 worktrees are in the factory's copy.

**Thoughts.**

1. Reusing your checkout as the factory's clone is a small change, not a new mechanism: the factory would take the clone's path from its config (or from where `manyhands-factory` was started) instead of requiring `clones/<name>`. The checks stay: a real directory, a `.git`, a remote that matches the configured URL. The dispatcher's polls would then keep that checkout current, which answers your Q4.

2. It saves one full copy (about 3.1 GB) and the duplicate poll work. It does not make that clone sparse: the checkout would still hold a worktree for every open item. That is the cost of materialized items being what the index reads. If you want it smaller than that, it needs option 1 (only the queues' tickets) on top, which is the poll change I described earlier and is a bigger piece.

3. Risks of using the checkout: the dispatcher's saves, merges and `ticket close` would land in it, and the person must not work in it (you say you do not). It must be registered in the factory's data directory, which is a different registry from your own. A path outside the factory directory also weakens the setup's checks that the clone is the factory's own (`check_clone` and the guard's `is_the_clones`), so those need rework and tests.

**What I propose to build, if you agree:** (A) a `path` for a repository in the factory config that may name an existing clone, with the same checks and an error that says when it is a link, not a directory, or has another remote; setup and the dispatcher use it everywhere they use `clones/<name>` today (about 8 places); the `manyhands-factory` skill says it. I would not touch the poll. I would leave option 1 as a separate ticket for you to file if the clone's size still matters after this.

Q5: A alone, or A plus option 1 here?
Q6: Is it right that the path is read from the factory's config (a person edits it), rather than the factory using whatever directory it was started from?

I have set the ticket to `waiting`.

— implementer, Hopper