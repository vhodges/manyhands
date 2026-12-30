---
id: 01MASXG2MFVH5FKA02PZ4RNE28
item_id: 01M99K4NC37W68AFB9GGYG430F
created_at: 2026-12-26T19:33:40.116919588Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Stopping before any code: the ticket says to decide the retention rule with the owner, and that is a choice between behaviors. I read src/repository/mutation/records.rs: request_records (state accepted or finished, accepted_at, finished_at), request_operations (cascade-deletes with its request) and confirmation_records (confirmation_ulid referenced from request_records). Today only an accepted record is ever deleted.

Question 1, what is the retention rule? Options: (a) age only: delete finished records whose finished_at is older than N days; (b) count only: keep the newest N finished records per scope_key; (c) both, a record goes when it is older than N days AND outside the newest M for its scope (so a busy repository keeps a floor of recent history and a quiet one keeps a window). My proposal: (c) with 30 days and a floor of 1000 per scope_key. At the factory's 288 polls a day that bounds a repository to about 9,000 records, not 100,000 a year.

Question 2, when does pruning run? My proposal: inside the same transaction that finishes a request, at most once per hour per data directory (injected clock, no real waits), so no new background task or CLI verb is needed. The alternative is an explicit maintenance verb, which is a new CLI contract.

Question 3, replay window. A retry of a request id is replayed from its finished record. I propose the retention age is far longer than any retry window, and that a record is never pruned while a journal row or a request_operations row of an unfinished request names it, or while a confirmation it references is still unexpired or unaccepted. Is that the right safety set, or do you want a different one (for example, never prune the newest record of each command per scope)?

Question 4, confirmation_records that belong to pruned requests: delete them when expired or accepted by a pruned request, yes or no?

Once you answer I will write the unit tests first (table-driven, a local registry in a tempdir, injected clock) and then implement. I have changed no file and left the status at waiting.

— implementer, Hopper