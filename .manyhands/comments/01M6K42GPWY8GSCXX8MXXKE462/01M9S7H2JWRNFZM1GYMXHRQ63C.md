---
id: 01M9S7H2JWRNFZM1GYMXHRQ63C
item_id: 01M6K42GPWY8GSCXX8MXXKE462
created_at: 2026-12-14T02:53:56.974694172Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Wave 07 Cycle 08b (vh-w8n63), design Part I: the implementation-queues RFC's decision 18 supersedes this ticket for factory agents. Each factory worker runs in its own sandbox with its own clone, data directory, home and commit identity, and the dispatcher publishes with the factory's own managed key. In this Cycle's runs every worker's commits and comments carry the worker's own identity (`Hopper <noreply@manyhands.invalid>`, `Dijkstra …`, `Lovelace …`), and the dispatcher's own commits (worker records, merges of main, closes) carry `Manyhands Factory <noreply@manyhands.invalid>`.

The RFC says this ticket is closed when the factory ships, so it is proposed for closure. The owner decides, and the close is theirs to approve. What it explored beyond factory agents, several identities chosen per request within one person's own clone, is not done; if that is still wanted, it would be a new ticket.