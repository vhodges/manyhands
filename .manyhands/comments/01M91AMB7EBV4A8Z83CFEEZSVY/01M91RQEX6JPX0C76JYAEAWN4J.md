---
id: 01M91RQEX6JPX0C76JYAEAWN4J
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-05T00:12:42.890544466Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 03 (vh-fz92n), approved 2026-12-04, which this Cycle builds on. A worker's clone is registered with `repo enable --local-only` (registry setting `repositories.publication` = off, never committed; it needs no publication remote, key or host trust, and skips the eligibility check of a configured clone's remote). In it, `item sync`, `repo sync`, `poll once`, `item republish`, `item resolve-history`, `conflict resolve`, `host approve`/`replace`/`observe`, `remote history`, `remote select`, `context retire`, `context cleanup`, `ticket close`, `ticket withdraw-closure`, `document promote` and `operation resume` of a remote target answer the new code `publication_off` (blocked, exit 3) before writing anything; saves and `comment add` answer `publication: not_requested` with nothing pending.

`context materialize --repo R --id <ID>` creates the ticket's worktree from an existing local branch `manyhands/ticket/<ID>` (or `manyhands/document/<ID>`). Preconditions: the clone registered first; its root on the primary branch with the configuration file unchanged; the branch a local branch, checked out nowhere else, its tree conforming and holding the item; the ticket not closed on the primary or at its branch's tip; no unfinished close, withdraw, promote, cleanup, retirement or poll materialization of it. It takes no remote-tracking ref, so the worker's clone made from the pack must hold the ticket's branch as a local branch.

Publication off is not a trust boundary (decision 8): the boundary is the sandbox without a key (Cycle 07) and the dispatcher's guard (Cycle 05). Known limit K-10: an operation still running while a root is removed and enabled again with the other setting may finish against the new registration.