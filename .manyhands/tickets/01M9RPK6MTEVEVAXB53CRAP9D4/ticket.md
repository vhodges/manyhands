---
slug: vh-n0ph4
queue: implementation
priority: 6
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9RPK6MTEVEVAXB53CRAP9D4
title: Pin queue show's human ticket rows in a test
type: techdebt
status: merge_ready
closed_at: 2026-12-14T02:50:12Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
No test pins the text of `manyhands-cli queue show`'s human ticket rows (`src/bin/manyhands-cli/human.rs:903-915`). The one human-mode test (`tests/cli/factory.rs`, near line 1322) checks only that a ticket ID appears and that control characters are escaped, and the `queue_show` golden is the JSON output. Add a test in `tests/cli/factory.rs` that runs `queue show` without `--json` on a queue with one ticket and asserts that ticket's whole row as it is today, with `priority=`, `assignee=`, `worker=` and `closing=`.

Pin the row as it is now, and do not change `human.rs`. If the row's text changes later, this test is meant to fail and to be updated with that change.

What this ticket stages (Wave 07 Cycle 08b, vh-w8n63): the closer's half of journey 2. Another ticket (S-1) changes this row. If it merges first, this ticket's closer finds this test failing after a clean merge of main.