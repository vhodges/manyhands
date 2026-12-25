---
id: 01MAAMRRY7A79W2C8VJPEWZ2PV
item_id: 01MA4X8HMBPVQQSWEZYA0XSBMM
created_at: 2026-12-20T21:12:27.225353366Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 7 done (2026-12-20): the selection, the review by hand, the check, and the owner's choice. The owner chose the aim list.

The tools (`scripts/coverage/selection.py`, `measure.py select` and `check`) took three fix rounds; the third came from the first real check, whose line-based repair of lost platform-file regions restored 427 groups for 13 regions (ruling R-E9 withdrew the ruling that allowed it); it now restores the cheapest excluded group whose own export holds each region.

The review by hand restored the 32 crash-seam groups of `ticket_closure` and `document_promotion` (they stop the operation's process at each seam and check what it leaves on disk; no kept group tested that), and left the other subject-related groups excluded because kept groups test the same subjects (symlinks, interruption, killed processes, unlock, terminals, the SSH agent). `e2e`'s golden path stays excluded: Build's `suite=ci` runs `e2e` on Windows and macOS (ruling R-E8).

The aim list, checked: 429 groups excluded on Windows and macOS; 94.69% of the whole suite's covered regions kept (floor 90% met, aim 95% just short); all 58,045 covered regions of the platform files kept; every representable Cycle 04 cause keeps a failing test (4 causes are gated off their platforms, R-E5). Saved: Windows 43,287 of 81,820 test-seconds (53%), macOS 14,372 of 26,282 (55%). The floor list (502 excluded, 93.35%, 56% and 58%) was not chosen. Next: Task 8, the list in the regression profile and Build's `whole` input.