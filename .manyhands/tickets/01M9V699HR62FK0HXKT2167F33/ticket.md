---
slug: vh-7dmf7
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9V699HR62FK0HXKT2167F33
title: Move the factory's pinned build to current main, then give the implementer take_status
type: task
status: done
closed_at: 2026-12-15T01:37:14Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
The factory runs the build of this repository that Devenv pins: `devenv.yaml`'s `manyhands` input, `github:vhodges/manyhands/19fe891d…`, which the deckhand account's Devenv shell puts on its PATH. Two changes merged on 2026-12-14 are therefore on main but not in use: vh-18wj1 (the dispatcher exits as soon as a stopped drain has nothing in flight) and vh-w4cqb (an agent's `take_status`, published with the worker record when the dispatcher takes a ticket, so a ticket being worked reads `implementing` at once; the pinned build refuses the key as `unknown_key`). Found by Wave 07 Cycle 08b's evidence review (finding I7).

Steps: (1) after the full suite passes on main (Cycle 08b's Task 17), move the `manyhands` input to that main commit, `devenv.lock` changing that input only; check that `nix build .#manyhands-cli` succeeds and that the Devenv shell's `manyhands-cli` is the new store path and holds vh-w4cqb's `take_status`; (2) close this ticket with the factory stopped; the owner pulls deckhand's checkout and restarts `factory run` (Cycle 08b's design Part B, R-20); (3) then add `take_status: implementing` to `.manyhands/factory/agents/implementer.md`, a definition change the owner approves by its digest; (4) the next implementer run shows its ticket at `implementing` in a person's clone while it runs.

Normal mode, not the factory: the pin is what the factory itself runs, and the guard refuses an agent's change to `.manyhands/factory/`. Tests: none new; the full suite already ran on the pinned commit.

Decided (owner, 2026-12-14): file it and do it after Cycle 08b's full suite passes on main; the agent works it in normal mode. The factory stays stopped from Cycle 08b's stop until the owner pulls deckhand's checkout and restarts with the new pin, so the definition change can merge with the pin move in this ticket.