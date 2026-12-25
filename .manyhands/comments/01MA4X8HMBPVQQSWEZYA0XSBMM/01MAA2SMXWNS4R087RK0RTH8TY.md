---
id: 01MAA2SMXWNS4R087RK0RTH8TY
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T15:58:21.903690142Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Approved (2026-12-20, the Cycle document's decision 9): the Cycle document, design and plan at revision 3, with the approval's edits in revision 4 (Cycle document `fc3ea7db`, design `72fdfcf4`, plan `b5479201`; revisions 3 and 4 not independently reviewed). Promoted to main with the owner's pre-authorization: `753abf46`, `4aee3425`, `6888264e`.

Decision 8: a platform file is one whose product code is gated (or that a platform `cfg` declaration brings in); gates only in a file's inline tests do not count (design R-20, F-17).

Decision 9: execution subagent-driven (Sonnet 5.5 high implementers, this session as controller for the measurement runs, the dispatches and the ledger); implementation authorized; the plan's three dispatches approved in advance (Task 2's Regression run, Task 9's Build runs on all platforms and on Windows with a filter), any other dispatch or rerun needing its own approval; the factory is not running, for Tasks 4 and 5. The owner's acceptance of the trade will be decision 10.

Next: plan Task 0 (merge main, download the reference and inventory JUnit files, `solo.txt`, the execution ledger).