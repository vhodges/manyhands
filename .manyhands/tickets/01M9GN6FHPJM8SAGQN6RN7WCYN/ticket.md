---
slug: vh-2twr9
queue: implementation
priority: 10
deps:
- 01MAQ890A7ZFTC6DTD80T9N9CJ
- 01MAW2NX66286JVG7SYFP0C3XT
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-29T18:48:50Z
id: 01M9GN6FHPJM8SAGQN6RN7WCYN
title: A factory close stopped after its checkpoint cannot be abandoned
type: bug
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Found while Wave 07 Cycle 06c (vh-0z35y) was implemented, in the scoped re-review of its final review's fix wave (2026-12-10). The owner chose to correct Cycle 06c's text and follow up here.

A factory close that stops after its checkpoint, for a reason that is not transient (a published primary that moved after the close's last check, `recovery_required`, `push_rejected`, or a cleanup that a person's push stopped), leaves its closure operation unfinished in the factory's registry (`<factory>/data`). The dispatcher tells the operator once (`close:`) and never sends it again.

No command abandons such an operation. `operation abandon` refuses every lifecycle record but a `context cleanup`'s: `reservation::abandonable` returns false for an ID in `ticket_closures` (`src/repository/remote/reservation.rs:928-939`), and the command answers `operation_not_found` for the close's ID and `invalid_input` for its child's (`src/repository/mutation/bind/abandon.rs:984-993`), as `src/repository/closure/run_pull_request_tests.rs:1904-1924` pins and `docs/RFC/cli-contract.md`'s `operation abandon` row says. The only command that acts on it is `operation resume`, which sends the close again with no tips (`src/repository/closure/lifecycle.rs:120-134`), as a person's close: it merges the primary as it now stands, with no approval check.

So the operator's choices are to resume it after checking what moved, or to leave it unfinished. Cycle 06c's `close:` notice and RFC text say so (its decision of 2026-12-10).

Wanted: a way to end an unfinished factory close without merging what moved, so that the operator can put the clone back to its published tips and have the ticket approved again. Options to weigh: let `operation abandon` reach a factory close's record (one whose request carries tips) after its checkpoint, with what it must undo or leave said; or a factory verb that does it. It touches the closure's recovery semantics, so it needs its own planning and review.

Owner decision, 2026-12-27: a new factory verb that ends an unfinished factory close without merging what moved, rather than extending `operation abandon`. It still needs its own planning and review, as above: what the verb undoes and what it leaves, how it puts the factory's clone back to the published tips, how the ticket is then approved again, and what `factory status` and the `close:` notice say.
