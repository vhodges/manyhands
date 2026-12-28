---
slug: vh-zjzva
queue: implementation
priority: 10
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-28T15:29:33Z
id: 01MAW2NX66286JVG7SYFP0C3XT
title: factory status judges the runnable harnesses by its caller's PATH, so it shows running agents as paused
type: defect
status: changes_requested
project: manyhands
manyhands_managed: true
manyhands_kind: ticket
---
`factory status` decides which harnesses the machine can run from the `PATH` of whoever runs it, not from the running dispatcher's: `status_harnesses` calls `runnable_set` with `machine_path()` (`src/bin/manyhands-cli/dispatcher.rs`). Run from another environment, it shows each agent whose harness that `PATH` lacks as paused with `harness_unavailable`, while the dispatcher goes on running it.

Seen on this project's factory (`deckhand` on defiant). The dispatcher runs in a Devenv shell whose `PATH` holds both `claude` and `opencode`. Over SSH as `deckhand`, `opencode` is on `PATH` (`/run/current-system/sw/bin`) and `claude` is not. On 2026-12-25 (vh-ra8h5, `01MAQ890A7ZFTC6DTD80T9N9CJ`) the implementer and the closer read paused with `harness_unavailable`. On 2026-12-27 at about 14:35 UTC the workers Hopper (implementer) and Lovelace (closer) read `idle: paused` while Hamilton, another implementer worker, was running vh-q7sk2.

Why it matters: `factory status` is how the operator, and a session checking the factory for them, tells a real pause from a healthy factory. A false `harness_unavailable` sends them looking for a broken install, and a real one is lost among the false ones.

Wanted: while a dispatcher is running, `factory status` reports the harnesses that dispatcher judged runnable, and judges by its own caller's `PATH` only when no dispatcher is running, saying in its answer which it did. One way: the dispatcher records its runnable set in its store when it starts (the store holds none today), and status reads it. A dry run keeps judging by its own `PATH`, since it is the run being checked.

Tests: a library test of the status reading, with a recorded runnable set and a caller's set that differs, with a dispatcher running and with none. No new SSH case. It changes `src/factory/` and the CLI's factory verbs, so the real-sandbox tests run outside the factory before its approval.

Filed 2026-12-27 on the owner's decision, split out of vh-ra8h5.