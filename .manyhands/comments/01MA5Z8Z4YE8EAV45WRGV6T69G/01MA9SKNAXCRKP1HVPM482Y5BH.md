---
id: 01MA9SKNAXCRKP1HVPM482Y5BH
item_id: 01MA5Z8Z4YE8EAV45WRGV6T69G
created_at: 2026-12-20T13:17:47.975690254Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
On the Wave 08 Cycle 04 branch (merged with vh-bj81s's close), eight of these 24 now pass under `core.autocrlf=true`: `factory::worker_tests`' seven and `factory::stage_tests::stages_and_their_statuses` (run A of 2026-12-20, at `6cd8af54`, the whole regression profile on Linux with the setting). The other 16 still fail, and nothing outside the factory does.