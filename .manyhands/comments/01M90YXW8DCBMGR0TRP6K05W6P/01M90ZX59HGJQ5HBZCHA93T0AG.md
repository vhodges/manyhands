---
id: 01M90ZX59HGJQ5HBZCHA93T0AG
item_id: 01M90YXW8DCBMGR0TRP6K05W6P
created_at: 2026-12-04T16:58:59.47938344Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
PRD draft created: Implementation Queues PRD, document `01M90ZWFGE80BXA859MT2YYMAG` (`docs/PRD/implementation-queues.md`), unpromoted on its own branch.

It follows the MVP PRD's format: 27 requirements in eight new areas (FACTORY, FIELD, WORKFLOW, AGENT, DISPATCH, WORKER, OPS, TRUST), seven acceptance journeys, success evaluation, risks, RFC dependencies and a roadmap, plus a section listing the MVP PRD 0.9 changes.

A fresh-reader review against the design and the MVP PRD found 14 contradictions, 12 gaps and 18 ambiguities. The minor ones are fixed in the draft. Notable fixes: the notification rule made consistent; the approval status always reserved for a person; "a person's change" defined as one that arrives from the remote; the script's operating features (logs, self-check, harness login, one dispatcher per machine, run once) and its full sandbox hiding list added; the stuck rule matched to the script; claiming left on the MVP roadmap.

Three open decisions for the owner, marked in the draft: (1) which changes after an approval keep it, since the closer's `merge_ready` save, its notes, the worker record and comments are all commits; (2) standing consent for the factory, amending MH-COLLAB-004/005/006 of the MVP PRD; (3) the dispatcher's own commit identity, which decides `closed_by`.