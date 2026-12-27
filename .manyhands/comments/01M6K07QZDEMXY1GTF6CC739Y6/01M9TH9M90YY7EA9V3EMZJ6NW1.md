---
id: 01M9TH9M90YY7EA9V3EMZJ6NW1
item_id: 01M6K07QZDEMXY1GTF6CC739Y6
created_at: 2026-12-14T15:03:48.496012993Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Plan:

1. Reload the record after Fixture::record saves it (the helper, so every test comparing reload(&r) with r is covered), as 806057d3 did for a sibling test.

2. Prove it with the test itself, run by exact name, plus the other checkpoint tests.

— implementer, implementer, Hamilton