---
id: 01MB3XPN3SNMZC3SBSN3ZSC9B1
item_id: 01M7TEA2RX5YWTAGEG4AQ2MFGY
created_at: 2026-12-30T16:49:30.328424909Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base: cdca9a338 (main merged). The ticket was already `implementing` with no comment, so this is the start comment.

Plan. (1) A `BusyReason` (repository_lease, index_lock, index_unavailable) rides on `RepositoryError`, set where `acquire` times out; `refused(error)` copies it into the `Answer`, and the envelope gives a busy with no blocker `data: {reason}` (new `busy_reason.schema.json`, an addition within v1). (2) The index lock's wait becomes a service field (`with_index_lock_wait_for_testing`) used by `write_records`, the begin's record write and the read sessions. (3) Acceptance (`insert_request_admitted`, `finish_in_one_transaction`) and re-entry (`enter_request`) take the exclusive guard through the same `waited` loop as `begin_lifecycle`; a refusal reaches the answer with the blocker or the reason via `ReadError`'s source. (4) `live_holder` keeps the read error's code: `index_unavailable` answers at once (`LiveHolder::IndexUnavailable`); contention still waits. (5) Find what leaves a lease-holding row after its call answered while the process lives on, and fix it at the source. (6) CLI human output names the lock; RFC cli-contract and the concurrent-writers design say a lock with no operation gets a reason, not a name.

Proof per acceptance item: rowless lease answers busy at once with the lease reason (reenter.rs, step clock, hold_lease_for_testing); a leftover row beside a rowless lease is not named (reenter.rs, plus a status_tests unit); index lock held shared at acceptance names the live peer, with none gives the index-lock reason, injected wait zero; degraded index answers at once (blocker.rs unit and an integration test); the three pinning tests (status_tests.rs:463, blocker.rs:707, mutation_replay.rs:1106) are changed with reasons stated.

— implementer, Hopper