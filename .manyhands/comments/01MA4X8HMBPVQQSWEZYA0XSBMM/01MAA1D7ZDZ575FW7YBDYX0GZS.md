---
id: 01MAA1D7ZDZ575FW7YBDYX0GZS
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T15:34:06.473164624Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Planning checkpoint (Wave 08 Cycle 05), 2026-12-20.

Base: main `73fda2ee`, merged into this branch at `3447e31e` (a merge, not a rebase). No build or test was run; planning used read-only research and `nix eval`.

Owner decisions so far (in chat, 2026-12-20; numbered as in the Cycle document): (2) coverage per test module, from one instrumented local run, with a script proposing which groups Windows and macOS skip and a review by hand; (3) the set keeps at least 90% of the whole suite's covered regions, aiming for 95%, every covered region in files with platform gates, and a failing test for every Cycle 04 cause, with the owner accepting the result at the end; (4) Windows and macOS Build regression runs use the set by default, pre-release ones too, a Build input runs the whole suite there, and Linux always runs everything; (5) the time watch divides totals by the run's speed against a committed baseline and warns over 1.25 times it, with a raw ceiling at 1.25 times the slowest runner speed measured (1.8); (6) the nightly's timeout moves into this Cycle (240 minutes) after the nightly of 2026-12-20 (run 50615983719) was cut off at 165 minutes on a runner 1.8 times slower, with 8,137 of 9,010 tests passed; (7) the documents are managed documents.

Documents (managed, each on its own branch, published): Cycle document `01MA9Y2XWH3NACYA3678FWB0FZ`, design `01MA9Y35DKSBT78RSBQ1549C3D`, plan `01MA9Y3CFJ6GYB0921BDFRKTS3`.

Reviews: round 1 at revision 1, source and feasibility (0 Blocking, 4 Important, 15 Minor) and contract and consistency (0 Blocking, 11 Important, 12 Minor), all settled in revision 2; round 2, a scoped re-review at revision 2 (0 Blocking, 5 Important, 15 Minor), settled in revision 3 except one question for the owner: whether a file whose platform gates are only in its inline tests counts as a platform file (recommended: no). Revision 3 (Cycle document `d0db8253`, design `e11d214f`, plan `6fce6771`) has not been independently reviewed.

Timing reference: Build run 50615081947 (Windows 81,820 test-seconds against Linux x86_64's 22,891; Windows' library 31,953). Coverage tool: `cargo-llvm-cov` 0.9.0 from Devenv's nixpkgs, with rustc's own LLVM 21 tools.

Open: the execution method (proposed: subagent-driven, as Cycle 04, this session as controller for the measurement runs and the dispatches); approval of the documents and authorization of implementation.