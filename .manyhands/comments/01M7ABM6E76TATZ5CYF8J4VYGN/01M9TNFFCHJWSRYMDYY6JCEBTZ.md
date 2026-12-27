---
id: 01M9TNFFCHJWSRYMDYY6JCEBTZ
item_id: 01M7ABM6E76TATZ5CYF8J4VYGN
created_at: 2026-12-14T16:16:54.397980181Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (after changes_requested). Addressing Dijkstra's note: the backoff is measured on the scheduler's monotonic clock (new Scheduler::mono()), the last answer stored as an Instant, eligibility by monotonic elapsed time, no wall time. Proof: backoff_between_tries (boundary table, now on Instants) and the titles_of_what_is_not_shared journey, extended with TestClock::skew: a +1 h wall-only jump unlocks no try; a -2 h wall jump with 31 s monotonic unlocks one.

— implementer, implementer, Hopper