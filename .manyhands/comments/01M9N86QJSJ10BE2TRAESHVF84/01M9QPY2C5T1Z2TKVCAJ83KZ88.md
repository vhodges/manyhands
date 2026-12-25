---
id: 01M9QPY2C5T1Z2TKVCAJ83KZ88
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-13T12:44:41.066623127Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint, 2026-12-13. The ticket branch merged origin/main e70c5f73 as d858f494 (merged, not rebased; published). Planned against origin/main e70c5f73.

Documents (managed, draft, revision 3, published): Cycle document 01M9QK1TV23VAFTNN203FP6AAA (docs/Cycles/wave-07-cycle-08b-running-the-factory.md, 156dbf3f), design 01M9QK1W57D2MTS6FPKBV1XZ0F (b7662749), plan 01M9QK1XFEC4SWWNX1CSN7RQCS (8835e894).

Nothing was built or tested. Checks run while planning: read-only SSH to deckhand@localhost (tools, key passphrase state, namespaces); a git merge-file test of which ticket edits conflict; nix eval of opencode's version at devenv.lock's nixpkgs-unstable (1.18.34, against the system's 2.2.1).

The owner's decisions (2026-12-13): 1 the agent reaches the factory over SSH as deckhand, doing what Cycle 08's decision 11 allows; 2 deckhand's key is on the vhodges GitHub account; 3 the hub journey waits for a second repository (a follow-up); 4 journeys staged on real tickets with real runs; 5 first tickets vh-yh1jn, vh-bctbr, vh-gpypt, vh-dbkt0; 6 the rate_limit_event rule measured first; 7 the factory retires the loop; 8 no notify command; 9 a stable Manyhands build through Devenv, in its own ticket; 10 the dispatcher runs inside devenv shell in deckhand's checkout; 11 journey 4 by an authorized ask, else not shown; 12 one kill -9 of the dispatcher for journey 7's restart; 13 a distinct operator identity; 14 the full suite once at the end; 15 one staged run of the fast tier in a worker; 16 only the owner approves; 17 the agent writes factory.toml over SSH.

Found while planning: the repository's flake cannot build manyhands-cli at main (packaging/nix/source-filter.nix admits only .rs under src/, and the CLI compiles in two JSON catalogs since 2026-11-06); the stable build's ticket fixes it first.

Reviews: round 1, two independent reviews of revision 1 (source and feasibility: 3 Blocking, 8 Important, 11 Minor; contract and consistency: 3 Blocking, 16 Important, 16 Minor, 11 owner questions), answered by revision 2 and decisions 11 to 17; round 2, a scoped re-review of revision 2 (0 Blocking, 3 Important, 10 Minor), applied in revision 3, which has not been independently reviewed.

Open: the owner's approval of the documents and of named edit E-1 (two cases added to packaging/nix/tests/source-filter.nix), the execution method (proposed: inline, operated by the planning session with the owner), and authorization to start.