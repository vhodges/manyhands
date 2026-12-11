---
id: 01M994R8NF5QXQE3Y817DBHENP
item_id: 01M91AMB7EBV4A8Z83CFEEZSVY
created_at: 2026-12-07T20:57:54.046927896Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Update from Wave 07 Cycle 05 (vh-j4qek), review-ready on 2026-12-07. Obligation 9 is now a requirement (decision 19, made at Cycle 05's security review), as written in Cycle 05's Cycle document (revision 9, document 01M967SK60272SECG4R0XMZ0Y1, obligation 9):

- Before indexing a worker's returned pack into the dispatcher's clone, bound its object count and its inflated size, since indexing inflates every object before the guard runs.
- Also bound its delta depth, or re-pack it, before indexing. The checks read object headers, and libgit2 follows a packed delta chain on each header read, so a chain of N objects costs about N squared over two steps, whatever the guard memoises.
- K-3 has no total for the bytes of new commits. The pack's bound is the only limit on them.