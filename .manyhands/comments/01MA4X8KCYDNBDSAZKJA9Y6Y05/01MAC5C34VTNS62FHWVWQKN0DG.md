---
id: 01MAC5C34VTNS62FHWVWQKN0DG
item_id: 01MA4X8KCYDNBDSAZKJA9Y6Y05
created_at: 2026-12-21T11:21:52.228916792Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 1 done (2026-12-21): the coverage tools read Linux x86_64's JUnit artifact whether it is split into partitions or not, together, and skip aarch64's (commit `68f4f6d4`). Tests: `python3 -B -m unittest discover -s scripts/tests`, 269 OK, three new in `LinuxReferenceTests`. Task review approved.