---
slug: vh-0r6wv
queue: implementation
priority: 30
worker: Dijkstra <noreply@manyhands.invalid>
worker_since: 2026-12-26T22:24:26Z
id: 01M99K4NC37W68AFB9GGYG430F
title: Prune finished request records
type: task
status: changes_requested
project: manyhands
team: core
manyhands_managed: true
manyhands_kind: ticket
---
Finished request records in a Manyhands data directory are never deleted: only an accepted record is released (src/repository/mutation/records.rs, around lines 977-984 and 1103-1107). Every request a front end makes through the mutation boundary leaves one for good.

Wave 07 Cycle 06 (vh-eqzn3) makes this visible: the factory's dispatcher polls each repository it serves through the ordinary `poll once` request every 300 seconds by default, about 288 request records a day per repository, roughly 100,000 a year, in `<factory>/data`. The owner accepted that for Cycle 06 and asked for this ticket (Cycle 06's decision 12, 2026-12-07). The desktop's and the CLI's own requests add to the same tables.

Scope: prune finished request records (and the rows that belong to them) after an age or a count, without breaking replay of a request that is retried within its window, the request records that recovery still needs, or any request a journal row still names; decide the retention rule with the owner; add the tests at the cheapest layer.