---
id: 01MAA5S12AFJFG4MXAM3KKRR5V
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T16:50:27.166692252Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 3 done (2026-12-20, `a40b385e`..`3502aca9`): the filing tools under `scripts/coverage/`: `group.py` (the design's group rule), `runner.sh` (a nextest target runner that files each test's profile, and its children's, under its group, pooled with `%1m`), `product.py` (the product-code rule and the platform-file scan: 646 product files of 1,274 under `src/`, 64 platform files), and `measure.py` `run` and `report`; 112 unit tests OK on Python 3.14 and 3.12. Function names from rustc 1.98.1's coverage data are v0-mangled (U-6, from a tiny test crate).

Task review (Opus 5.5): needs fixes; one fix round addressed both Important findings (a failed or partial merge could silently drop a group's coverage; the report did not check `src/` against the run's commit) and the spec gap (the classes of loss in the summary), plus two minors carried by ruling R-E4; the scoped re-review found all addressed. Next: Task 4, the trial on four groups, run in its own systemd user unit with the factory stopped.