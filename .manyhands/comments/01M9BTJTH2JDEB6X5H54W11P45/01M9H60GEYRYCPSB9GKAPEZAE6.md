---
id: 01M9H60GEYRYCPSB9GKAPEZAE6
item_id: 01M9BTJTH2JDEB6X5H54W11P45
created_at: 2026-12-10T23:53:28.159671542Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-10, at `40d93923` on the ticket branch (pushed). Main `c21a5394` is merged; `git merge-tree --write-tree HEAD origin/main` is clean.

Gates: static gates (check, fmt, clippy `-D warnings`) clean at `38a13062`. Fast tier once at `04fe7bb6` (2 h 31 min, under load): every target passed but two library tests, which passed alone, and the four known desktop scheduler load flakes. The two: a 06c rails row whose test clock read real time (made independent of it, test only, in `c9037f2a`, then passed alone with the static gates; rulings 17-6 and 17-7) and `confirmed_identity_overridden_by_include_writes_no_checkpoint` (unchanged by 06c). SSH tier at `38a13062`: ticket_closure, document_promotion, mutation_remote, ssh_transport, remote_observation, remote_synchronization, remote_merge_recovery, remote_polling and cli_remote, 1,459 cases, all passed (1 h 35 min).

Acceptance A-1 to A-17: all pass or are written as planned. The tests are named per row in the Cycle document's Acceptance table, and the commands, counts and times are in the execution ledger's Gate Runs.

Review:
1. Tasks 1 to 16 each had a task review. Tasks 1, 2, 7 and 10 also had a design checkpoint on the most capable model. Tasks 1 and 12 each needed one fix round.
2. The final review was three reviews on the most capable model, one per area: 0 Critical, 3 Important and 23 Minor in all. One fix wave took 24 items with decisions 12 and 13. Its scoped re-review left one open item and three new Minors. The owner decided the open item (decision 14), and a residual round fixed all four. Its re-review found 4 of 4 addressed and nothing new. The fast tier then caught one 06c rails row that depended on real time under load (ruling 17-6); a test-only round fixed it (`c9037f2a`), with a scoped review: 0 Critical, 0 Important, 2 Minor, no code change (ruling 17-7).

Owner decisions in execution (2026-12-10):
10. Named edits E-17 and E-18 (Task 8, the host backoff).
11. Named edits E-19 and E-20 (Task 13, the carried findings).
12. A close that answers success while the published primary shows no closure is stopped and told (`close_stopped`, one `close:` notice), not sent again.
13. A person's closure, judged with a transient code while the close left its operation unfinished, is sent again once and then paid `closed_elsewhere`.
14. `operation abandon` refuses a close's operation, so the `close:` notice and the RFC say that no command abandons it yet, and that `operation resume` finishes it as a person's close, merging the primary as it now stands with no approval check. Follow-on: vh-2twr9.

Known Limits found in execution, now in the Cycle document:
- The poll after a close stopped past its checkpoint answers `ok`, so the ticket is let go and the repository is not skipped (measured; the planned held-ticket limit does not occur).
- No command abandons an unfinished factory close (vh-2twr9).
- A park's resolution whose publication waits is published as the branch stands when it is sent again.
- A set-up repository's host must be reachable when setup runs again.
- A run whose sandbox or program fails after the host started it counts as a run with no commit, not a host failure.
- A tick without its definitions tells a mark to the operator only.
- `factory clear` with an unreadable `factory.toml` cannot list a delisted run.

Documents: the Cycle document (revision 5: decisions 10 to 14, acceptance results, the Review Record's execution rows, Known Limits) and the design (Amendments In Execution) are saved and published on their branches. The RFC amendments D-1 to D-3 are on the ticket branch.

For the owner's review: the execution ledger's 78 rulings (listed in the session's hand-off), especially 9-1, 9-3, 10-6 and 11-1, and the 17-x rulings of the final review.