---
id: 01MB167ABBGPV6QJ9EXD2TGTFD
item_id: 01M4H33R34Z7C7EEKTY1ZCT950
created_at: 2026-12-29T15:20:57.473473217Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...901280eef3662ff4f5066461bea4383bf5c2e0d8, focusing on fix 99fce41cc since my previous review (01MB14R9P35BVN2VA5VWJAHTQG). Read the ticket, approved design, review history, latest implementer evidence (01MB15YEJPYT47GR99G3G4M96B), and the implementation/test delta. The remaining Important finding is addressed: recomputation now reads the current image through conflict_worktree_digest, whose owned reader checks ancestors and opens the leaf no-follow, rejecting symlinks and non-regular/executable images. Its digest is compared with the expected bytes using the same prewrite wire format; an unreadable/replaced image refuses before put_back. The new identical-bytes symlink case exercises that refusal. Earlier findings remain addressed. No Blocking or Important findings remain; review passed.

Verification: git diff --check main...HEAD passed. Ran devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::remote::sync::tests::give_up_cases::an_installed_but_unrecorded_conflict_is_given_up -- --exact: 1 passed, 0 failed, 0 ignored (including the Unix symlink case). No sandbox test was selected or skipped. Did not repeat the implementer's broad runs, run the regression suite, or access CI. Changed no implementation or test files.

Next: the person checks the branch's latest covering CI run before setting merge_approved; the closer follows the factory checks.

— reviewer, Dijkstra