---
slug: vh-xqdpy
deps:
- 01MA29EDX0RMGA1SNRSV9QQVM9
queue: implementation
priority: 10
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-28T01:53:50Z
id: 01MAVWND0EVXTEX4G6GKD7FB3Z
title: A first poll of an empty remote reports main as history_unknown instead of unpublished
type: task
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
A first `poll once` against an empty remote (a repository made with `repo create`, whose remote has no `main` yet) reports `refs/heads/main` as `history_unknown`, with the guidance "Publication history is unknown; inspect remote state before proceeding." Nothing is wrong and there is nothing to inspect: main has never been published. The answer sends the person looking for a problem that is not there, and the getting-started skill has to explain it away (`skills/manyhands-getting-started/SKILL.md`, "A remote with no `main` yet": "reports `refs/heads/main` as `history_unknown`: nothing is wrong").

Cause: `absent_tracking_state` in `src/repository/remote/poll.rs` reads an unadvertised target from its previous fetch evidence, and the primary has none, so it "stays unknown" (`PollTrackingState::HistoryUnknown`). A context branch with `NeverPublished` evidence already reads `unpublished` ("The remote context is not published yet; item sync publishes it.").

vh-km5zg (01MA29EDX0RMGA1SNRSV9QQVM9) lets `repo sync` make a new repository's first publication of main to an empty remote. Its `primary_publication_evidence` (`src/repository/remote/sync.rs`) tells a main this clone has never seen published from one that was published and later deleted. This ticket builds on that evidence and depends on vh-km5zg.

Wanted:

- A poll that finds no main on the remote, where this clone has never seen main published (the same evidence `repo sync` uses for its first publication), reports `refs/heads/main` as `unpublished`, with guidance that names `repo sync` as the step that publishes it (not item sync, which the context guidance names).
- A main that was published and is now absent keeps today's answer: only the never-published case changes.
- The skills say `unpublished` for this case: the getting-started step above, and the `unpublished` row of `skills/manyhands-polling-and-index/references/poll-results.md` (today only for a context), with the installed copies refreshed.

Tests: a library unit test of the classification (the `poll_tests.rs` pattern), covering never published, published then deleted, and a context branch unchanged. No new SSH case.

Proposed by the implementer (Hopper) and the reviewer (Dijkstra) on vh-km5zg on 2026-12-27; the owner chose to file it the same day.