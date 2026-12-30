---
id: 01M9RZEN5ANVG96JY75K7BHJ33
item_id: 01M9RPK6MTEVEVAXB53CRAP9D4
created_at: 2026-12-14T00:32:44.441941809Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Plan: (1) in tests/cli/factory.rs add a test that registers one ticket (queue build, priority, assignee, a worker) via World::tickets, runs `queue show --name build` without --json and asserts the whole ticket row, with priority=, assignee=, worker= and closing=; (2) run it by exact name; (3) static gates and the fast tier's cli target at review_ready. human.rs stays unchanged.

Acceptance: the new test asserts the full row text.

— implementer, implementer, Hopper