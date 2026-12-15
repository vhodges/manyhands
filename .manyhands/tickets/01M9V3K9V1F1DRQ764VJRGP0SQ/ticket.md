---
slug: vh-gspkn
queue: implementation
priority: 23
assignee: Vince Hodges <vince@imbas.ca>
worker: Lovelace <noreply@manyhands.invalid>
worker_since: 2026-12-15T12:37:06Z
id: 01M9V3K9V1F1DRQ764VJRGP0SQ
title: A list read still builds the presentation rule twice
type: techdebt
status: merge_approved
manyhands_managed: true
manyhands_kind: ticket
---
From vh-fc17c's review (Minor). In `src/repository/read/items.rs`, `list_items` builds `Presentation` twice, once in `stored_items` and once through `stored_problems` → `presented_problems`, repeating the configuration and contexts queries; `substitute_observed` (about line 940) still calls `presents_item_contexts` itself. Pass one `Presentation` through the combined reads, as `index_status` now does. No output change; `read_items`, `read_comments` and `read_repository` stay green.

Queued (owner, 2026-12-14).