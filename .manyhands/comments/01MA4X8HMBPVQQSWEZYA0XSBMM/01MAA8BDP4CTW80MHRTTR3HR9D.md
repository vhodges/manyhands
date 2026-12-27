---
id: 01MAA8BDP4CTW80MHRTTR3HR9D
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T17:35:27.120529452Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Tasks 4 and 6 done, and Task 3's tools fixed by what the trial found (2026-12-20).

Task 4, the trial (four groups, run in its own systemd user unit with the factory stopped): the instrumented build of every target took about 4 minutes (39.3 GB peak, the build), 25 tests passed, the report took 30 s; profiles 2 to 8 MB per group and binary, exports 0.3 to 2.3 s and at most 2 GB; the full run projects to about 723 exports, 10 to 20 minutes of reporting and a few GB on disk, well inside the checkpoint's limits. It found a Critical defect: the 11 SSH-harness targets compile the library's source as `tests/../src/…`, and the report dropped those paths, so their coverage read as zero. Fixed (round 2), then a regression in the fix (two spellings of a file overwriting each other) and five items from the design-checkpoint review (round 3); each round re-reviewed. The `mutation_remote` trial group now covers 19,368 product lines. 165 unit tests OK on Python 3.14 and 3.12.

Task 6, the cause table (`scripts/coverage/cycle-04-causes.json`): 62 causes over the 682 Cycle 04 inventory failures (52 Windows over 607, 10 macOS over 75; 43 single-failure causes), each failure in exactly one, checked by the reviewer by script. Four causes have no test that still runs on their platform (Cycle 04 gated them off); ruling R-E5: the selection lists them and does not fail on them.

Next: Task 5, the whole measurement run, in its own unit.