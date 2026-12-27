---
slug: vh-2r189
queue: implementation
priority: 5
assignee: Vince Hodges <vince@imbas.ca>
id: 01M9RPJP6SKA915ASN97FH18PC
title: queue show prints closing=false on every ticket row
type: defect
status: merge_ready
closed_at: 2026-12-14T01:45:40Z
closed_by: Manyhands Factory <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: ticket
---
`manyhands-cli queue show` (human output, `src/bin/manyhands-cli/human.rs:903-915`) prints `closing=false` on every ticket row. A ticket is closing only in a pull-request repository, between its close and the merge of its pull request, so on most rows the field is noise, and it sits between `worker=` and the root path, where it is easy to misread. The `--json` output stays as it is.

There are two renderings, and the owner chooses: (A) leave the field out when the ticket is not closing, and print the word `closing` in its place when it is; (B) replace `closing=` with one field, `state=open` or `state=closing`, on every row. Before writing any code, ask the owner in a comment which one they want, set the status `waiting`, and stop. Take the ticket up again once the owner's answer is in a comment.

Put this ticket's test in `src/bin/manyhands-cli/human_tests.rs` (a unit test of `queue_show`'s rendering), not under `tests/`: another ticket is adding a test under `tests/cli/` at the same time.

What this ticket stages (Wave 07 Cycle 08b, vh-w8n63): journey 3 (the implementer asks the person and waits), and, with the ticket that pins this row (S-2), the closer's half of journey 2.