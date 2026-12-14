---
id: 01M9TMBZ95QFYNWZEKN74JWMF9
item_id: 01M7ABM6E76TATZ5CYF8J4VYGN
created_at: 2026-12-14T15:57:31.09075396Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Plan: (1) Tries::Pending carries the time of the last busy/failed answer; (2) a new try waits BACKOFF (5 s after the 1st, 30 s after the 2nd) on the scheduler's clock (scheduler.utc(), injectable); cap of 3 and Found/Gone unchanged; (3) update K-3 in the Cycle 03a doc. Proof: unit test backoff_between_tries (table, hand-moved times) and the journey titles_of_what_is_not_shared extended: notifies inside the interval use no try, TestClock.advance(31 s) before each later try.

— implementer, implementer, Hamilton