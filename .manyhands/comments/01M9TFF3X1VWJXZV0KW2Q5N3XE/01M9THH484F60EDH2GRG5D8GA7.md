---
id: 01M9THH484F60EDH2GRG5D8GA7
item_id: 01M9TFF3X1VWJXZV0KW2Q5N3XE
created_at: 2026-12-14T15:07:54.239282681Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Plan: in the 'system folders' row of harnesses_and_sandbox_paths (src/factory/config_tests.rs), give refuse_sandbox_paths only the system folders that exist on the machine (Option 1); the want list follows from the entries, so a host still checks /sys. Acceptance: passes in a worker with no /sys (proved by running the test here, where /sys is absent); on a host /sys exists, so the filter keeps it and it is still checked.

— implementer, implementer, Hopper