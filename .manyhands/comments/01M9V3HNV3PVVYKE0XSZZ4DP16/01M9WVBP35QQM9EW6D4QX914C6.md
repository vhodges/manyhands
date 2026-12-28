---
id: 01M9WVBP35QQM9EW6D4QX914C6
item_id: 01M9V3HNV3PVVYKE0XSZZ4DP16
created_at: 2026-12-15T12:38:10.540818883Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start, and a pause before code: Option 1 is decided, but it changes the sync contract and the ticket says the RFC comes first. Base SHA 702c6511.

What I found: `item sync` integrates in stages (RFC "Deliberate Item Synchronization"): the Context stage merges the remote copy of the branch, the Primary stage merges main (`Merge primary into <kind> <ULID>`). A conflict today leaves a journaled `ConflictPending` operation in `src/repository/remote/sync.rs` (windows, `conflict show`/`resolve`, `operation resume`), and `comment add` publishes through the same path. The change touches that state machine, the JSON answer and `schemas/`, the CLI contract and the Git-workflow RFC, and possibly the desktop.

Plan if the answers below are as I propose:
1. Amend `docs/RFC/git-workflow-and-conflict-recovery.md` and `docs/RFC/cli-contract.md` (the RFC first).
2. Unit tests in `src/repository/remote/sync_tests.rs` using a local `file://` remote, not SSH: a Primary-stage conflict publishes the branch's own commits, reports the warning, writes no conflict state and leaves the branch unmerged; a Context-stage conflict is unchanged; a clean merge is unchanged.
3. Implement in `sync.rs` and thread the warning through the CLI and `comment add`.
4. One SSH case at most, for `comment add` end to end only if the transport matters; otherwise none.

Questions:
1. Scope. Only a Primary-stage conflict (merging main) is bypassed. A Context-stage conflict (someone else's push to the same branch) stays `recovery_required`, since pushing our tip would be non-fast-forward. Right?
2. Which commits are published. The branch tip as it stands before the merge, including the person's checkpoint commits and any earlier clean main merges, and not the failed merge. Right?
3. Answer shape. Item sync answers `ok` (exit 0) with publication `published` and a new warning `primary_merge_conflict`, listing the conflicted paths (not contents), with no conflict record and no `operation` left unfinished. The same warning goes in `comment add`'s answer. Is a warning a new field in the CLI's closed output data (a contract addition), or should it be a new outcome code instead?
4. Later syncs. Each later `item sync` or `comment add` retries the merge and, if it still conflicts, warns again. Nothing remembers the conflict. Right? (The alternative, a stored record that `conflict show` lists, is a larger mechanism.)
5. Factory. The dispatcher's `refuse_divergence` setting and the factory close keep stopping with `merge_required` as in the 2026-12-09 and 2026-12-10 amendments. Is that unchanged?
6. The first publication of a never-published branch with a conflicting main: publish too?

I stopped here and set `waiting` so as not to guess past the contract.

— implementer, implementer, Hopper
