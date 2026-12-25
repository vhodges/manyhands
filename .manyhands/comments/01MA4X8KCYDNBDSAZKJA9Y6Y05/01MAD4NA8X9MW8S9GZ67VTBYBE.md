---
id: 01MAD4NA8X9MW8S9GZ67VTBYBE
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T20:28:40.358837038Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Final runs (2026-12-21), at `31a16ebc`: the set run Build 50851764064, the whole run 50851769652 and `suite=ci` 50851776237. Longest job per platform, set run: Windows 38.4 minutes (was 62.9), macOS 40.7 (48.5), Linux x86_64 47.2 (141.5), Linux aarch64 35.9 (136.6); whole run: 54.2 (90.7), 59.5 (67.4), 47.4 (109.4), 37.3 (142.7). vh-qvz7e's five tests passed first time on Windows in the whole run. Three macOS jobs never got a runner (GitHub's macOS supply) and passed on rerun.

Nine tests failed once; on the owner's decision 20 the failed jobs were rerun once. All passed except three Windows SSH cases that read the test server's receive updates without settling its audits, a race the faster D: disk exposed. Decision 21: the fixture's barrier is added before every such read in `tests/remote_synchronization.rs` and `tests/document_promotion/quality.rs` (`894f3050`; both targets whole locally, green); follow-on tickets vh-qzrw7 (the same pattern elsewhere) and vh-j01tj (the flakes seen once). The timeouts are set from the runs (`50deee1b`): Windows 115, macOS 120, Linux x86_64 95, aarch64 75; a filtered run 345. Next: a filtered Windows run of both changed targets, and a filtered run on all platforms after the timeouts commit.