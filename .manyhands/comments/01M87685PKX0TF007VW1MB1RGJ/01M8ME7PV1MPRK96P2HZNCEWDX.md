---
id: 01M8ME7PV1MPRK96P2HZNCEWDX
item_id: 01M87685PKX0TF007VW1MB1RGJ
created_at: 2026-11-29T19:59:13.026358903Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 4, 2026-11-29 (Tasks 1 to 4, the repository side). Ledger at `ba4227da`; main unchanged at `4d5590d7` since the Task 0 merge. Each task: one implementer (Sonnet 5.5, high), then a fresh reviewer; every task review approved with no Critical or Important finding. Minor findings are listed per task in the ledger and deferred to the final review.

Task 1, the primary's name (`a4027b8b`, `ee58c19e`): every label and sentence names the configured primary; "Update <primary>" in a pull-request repository, "Share <primary>" in a direct one; `primary_has_local_commits` lists the commits with no retry; a pull-only update's failures say "Couldn't update" (Ruling 1-1). Named edits E-2 and E-12. Review (Sonnet): 6 Minor.

Task 2, a pending setup's link and cancel (`379f3b09`): the scheduler keeps `inspect_repository`'s setup ID and link on the repository's schedule under one sequence; the row's menu offers Open pull request page / Copy link (or the branch sentence and Copy branch name), Cancel setup… and Check now; `Intent::RepoSetupCancel` through the generic confirm; a first-time cancel that unregistered drops the schedule (E-15, Ruling 0-4). Named edits E-1 (the cancel and the five missing commands), E-5, E-5b, E-8, E-11, E-15. Review (Opus): 9 Minor; one to triage at the final review, whether a cancel that unregistered should close the repository's tabs and selection as Remove does (Ruling 2-4).

Task 3, the checkout warning (`afbdfcab`): "Not on <primary>" or "<primary> has changes" on the row, after Needs attention, with the design's sentence; a published first-time setup carries the sentence instead. `Inspected` boxed and the lint allowance removed (Ruling 2-5). Named edit E-18 (precedence rows, `checkout: None` literals). Review (Sonnet): 3 Minor.

Task 4, Add repository's mode and forge (`ed5fc7c3`, `f96f1316`): By pull request / Directly preset from the remote, the forge fields for an unrecognised host, one `RepoEnable` with remote, mode and forge and no remote select in pull-request mode; a configured folder shows its mode as text and sends today's requests (R-31); a refused pull-request add says why in the open sheet and in Activity. A `busy` row that waited on the worker's real 100 ms retry was dropped (Ruling 4-1). Named edits E-1 (`RepoEnable`'s fields), E-6, E-7. Review (Opus): 8 Minor; one to triage at the final review, moving the preset table from shell tests to a window-free model table.

Tests run so far: only each task's new and edited tests, each by exact name, each seen red first where it pins new behaviour, plus the three static gates before each commit. The fast tier has not run; it runs once at Task 15.

Next: Task 5 (the closing state), then Task 6a, the lifecycle plumbing's checkpoint, which is posted here before any code of Parts F and K.