---
slug: vh-km5zg
queue: implementation
priority: 30
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-27T05:42:02Z
id: 01MA29EDX0RMGA1SNRSV9QQVM9
title: Publish a new repository's first main branch to an empty remote
type: task
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
A repository made with `repo create` cannot publish its first main branch through Manyhands. The skills tell the person to push main with their own Git first (`skills/manyhands-getting-started/SKILL.md`, step 6, "A remote with no `main` yet"): a first `poll once` against an empty remote reports `refs/heads/main` as `history_unknown`, and a `repo sync` answers `invalid_configuration` and leaves an unfinished `fetch_observed` operation that makes every later sync answer `busy` until the person has pushed main and the operation is resumed (`skills/manyhands-recovery/SKILL.md`, "Verified once"). Both were seen once and not reproduced.

Found while planning Wave 08 Cycle 01 (vh-4nrmr) on 2026-12-17: "initialize a repository, then share it" is one of the owner's golden-path flows, and the end-to-end journeys can only follow the documented path, with the test pushing main as the person would. The owner chose to file this outside Wave 08.

Wanted:

- `repo sync` (or the first publication) puts a new repository's main branch on an empty remote, so a person never needs Git to start sharing; or, if that is not wanted, a plain answer that names the person's step.
- A sync against an empty remote leaves no unfinished operation behind.
- Cycle 01's new-repository journey (`tests/e2e/`) then drops its Git push and runs through Manyhands alone.

Reproduce first: the e2e target's fixture can delete the server's seeded `main` to make an empty remote.