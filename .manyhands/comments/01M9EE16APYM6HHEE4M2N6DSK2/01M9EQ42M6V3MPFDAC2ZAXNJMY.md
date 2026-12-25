---
id: 01M9EQ42M6V3MPFDAC2ZAXNJMY
item_id: 01M9EE16APYM6HHEE4M2N6DSK2
created_at: 2026-12-10T00:55:14.614664068Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 06c (vh-0z35y), whose documents the owner approved on 2026-12-09 (its decision 8): docs/Cycles/wave-07-cycle-06c-closing-notices-and-rails.md (01M9EESP3AJB4BPG6EDZWS4T8D) and its design and plan. Nothing has landed yet; names are as planned.

Its obligation on Cycle 07b: 07b's host reports RunEnd::RateLimited (a variant 06c adds) when a harness's rate-limit patterns match, after packing out. 06c's rails then count that run for nothing and back its worker off for rate_limit_backoff_minutes (default 30); a RateLimited end wins over the dispatcher's own timeout or stop --now ending.