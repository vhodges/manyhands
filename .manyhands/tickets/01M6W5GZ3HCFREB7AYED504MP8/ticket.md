---
slug: vh-ez4y9
id: 01M6W5GZ3HCFREB7AYED504MP8
title: Desktop repair sheet for unknown remote history
type: feature
status: open
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Give the desktop a repair sheet for remote history that is unknown, so the
owner can resolve contexts without the CLI. Follow-on to
`01M66HFV44YXNQ7ANJVA16TQ1H` (vh-hyksw), decision 8 of
`docs/plans/2026-11-07-remote-history-repair-design.md`. vh-hyksw delivers
the library, the CLI and the desktop's guidance text. This ticket delivers
the sheet.

## Depends On

- vh-hyksw merged. It provides the read `remote history`, the confirmable
  `item resolve-history --as publish|release`, and
  `LifecycleWayOut::ResolveHistory`.
- Wave 04 Cycle 04 (Settings sheet) and Cycle 05 (existing sheets and
  dialogs) set the sheet conventions. Consider folding this into Cycle 05.

## Scope

- A sheet listing the repository's unresolved contexts, driven by the same
  library read the CLI uses (it fetches first). For each context, show:
  - the title, slug and branch;
  - the local head, and whether a tracking ref exists;
  - whether the remote has the branch;
  - if it does, the relation (same, local ahead, remote ahead, diverged)
    with commit counts each way.
- Per-row actions for a context absent from the remote:
  - **Publish**: the confirmed `resolve-history`, followed by the ordinary
    Share;
  - **Release local copy**: the existing context release;
  - **Keep local**: no action.
- A context the remote has is shown as resolved, with what the next Share
  will do. Diverged ones point to the existing conflict path.
- A confirmation refused because the remote moved re-reads and shows the
  new state.
- Entry points:
  - the lifecycle dialog's blocked body
    (`src/desktop/view/lifecycle/prepare.rs` `blocked_body`, buttons from
    `repair.rs`) when the way out is `ResolveHistory`;
  - a Share failure caused by history that is unknown
    (`src/desktop/model/publication.rs`), modelled on `SyncOffer::Republish`;
  - the cache-loss flag, which Wave 04 Cycle 03's Needs attention would
    surface, if available.

## Acceptance

- Model tests, per `AGENTS.md`'s desktop rule (behavior, not appearance):
  - the rows and the actions enabled for each relation;
  - what the service receives for publish and release;
  - a refused confirmation leads to a re-read;
  - each entry point opens the sheet for the right repository.
- On-screen check by the owner on Linux Wayland.
