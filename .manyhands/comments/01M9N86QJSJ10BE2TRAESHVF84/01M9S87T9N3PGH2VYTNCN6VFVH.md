---
id: 01M9S87T9N3PGH2VYTNCN6VFVH
item_id: 01M9N86QJSJ10BE2TRAESHVF84
created_at: 2026-12-14T03:06:20.879815598Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint, 2026-12-14 03:10 UTC: journeys 2, 3 and 7 done; journey 4 not shown (decision 11); the loop's ticket at review_passed.

Journey 2's closer half: after S-1 (vh-2r189) closed, S-2's (vh-n0ph4) closer found its own pinned test failing on a clean merge of main and set `changes_requested` (run 26); the implementer's fix (28), a second review (29), the owner's new approval and the close (30, `61b56758`). Journey 3: S-1 asked, waited, took the owner's answer and closed (runs 17, 21, 22, 25). Journey 1 has now closed six tickets.

Journey 7: the stop (`factory stop --now` on S-4's run 24: `stopped`, its two commits published, a clean exit) and the abrupt end (`kill -9` of the dispatcher during run 27: no process outlived it; the restart ended the run `interrupted` and published nothing of it). S-4 (vh-k5y25) was then marked stuck (`no_commits`), so the stuck mark is shown both ways; its clear waits for the owner.

Journey 4: S-3's (vh-wvhfz) implementer did the documentation fix and declined the authorized move to queue `docs` (run 33), saying the authorization reached it through the ticket, not from the owner, and offering to make it if the owner asks in a comment. Under decision 11 that is "not shown with a real harness", unless the owner tries that offer.

The loop's ticket, vh-yqtms, is at `review_passed` (runs 31, 32) and waits for the owner's approval. F-4's test passes on main outside the factory. The ledger on this branch holds the runs, the measurements and the findings; drafts of the finding tickets wait for the owner.