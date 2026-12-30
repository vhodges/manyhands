---
id: 01MAX2E17G99HASGHRGSV1DTYM
item_id: 01MAW2NX66286JVG7SYFP0C3XT
created_at: 2026-12-28T00:57:29.367360964Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base f7518d3dc. Plan: (1) migration 'harnesses' adds a one-row table the dispatcher writes at start (non-dry) with its runnable set; (2) status_of reads it when a dispatcher is running and uses it in place of the caller's set, else the caller's; (3) FactoryStatus/DTO/schema/fixture/RFC row gain harnesses_judged_by (dispatcher|caller|null); dry run keeps its own PATH (it never writes). Tests: a library test in status_tests.rs with recorded set vs differing caller set, dispatcher running and not running; store test for the record round trip.

— implementer, Hamilton