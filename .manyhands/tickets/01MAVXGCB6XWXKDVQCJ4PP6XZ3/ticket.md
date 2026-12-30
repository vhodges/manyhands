---
slug: vh-23txt
id: 01MAVXGCB6XWXKDVQCJ4PP6XZ3
title: 'AGENTS.md: run the tests that name a changed answer, and repository_enablement for src/repository.rs'
type: task
status: done
project: manyhands
team: core
closed_at: 2026-12-27T14:15:51Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
The nightly Regression run on main b90bf583 (run 52104471690, 2026-12-27) failed on six tests broken by four tickets, each in a target its area's row in AGENTS.md's "The area's own tests" does not list, so none showed before the nightly. Follow-ons: vh-q7sk2 (five stale tests) and vh-zm5qc (a symlinked configuration answers internal_error).

Three of the four changed an answer on purpose (vh-vsfbp the recovery actions of a busy answer, vh-6k4q6 the error kind of a wrong passphrase, vh-0r6wv a new registry table), and a search for the old value finds every broken test: `[RecoveryActionKind::RequestRetry]` in 12 test files including c5_poll.rs, `SshTransportErrorKind::TransportUnavailable` in 19 including comment_publication.rs, `"request_records"` in 16 including both schema tests. The fourth (vh-9gry9) changed an error kind without knowing it, which only a table row catches: `repository_enablement` tests the repository configuration and is not listed for src/repository.rs.

Owner-approved change (2026-12-27):

- A rule in "The area's own tests": a change to a value that tests assert (a result code, an error kind, a recovery action, guidance text, a golden fixture, the registry's tables) also runs, by exact name, each test that names the old value.
- The test regime's step 2 points to it, so a break of such a test is no longer left to the nightly.
- `repository_enablement` added to the src/repository.rs row.

AGENTS.md only: nothing reads it and CI ignores root Markdown, so no tests run for this change.