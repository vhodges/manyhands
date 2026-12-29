---
id: 01MB12DJ5KVETVZWM6BHSNPJVR
item_id: 01M4H33R34Z7C7EEKTY1ZCT950
created_at: 2026-12-29T14:14:37.250280056Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...8c4929097f69b6f2e6566239ee5b494772c1dd6d, concentrating on the fixes since my prior review (01MB0R9EXMF5KSATQA2KAZY27D), the approved design, and Hopper's new evidence (01MB120R0VYEEEFHDYE9KWPXRP). Changes requested: one Important finding remains. The two raw pending-step exclusions, the GivenUp mapping/retention changes for prepared phases, and moving the ownership check and immediate transaction before put_back address the source defects in prior findings 1, 2 and 4.

Important — prior finding 3 is only partially fixed: the actual install-before-record crash window is still not givable up. In sync.rs:4095-4114, install_conflict runs before either merge metadata or written-path digests are recorded. A crash there leaves applying with neither record. lookup_in now reaches that step, but judge_give_up requires those missing digests and recorded metadata (give_up.rs:491-532), so it answers worktree_unproven rather than proving and recording the installed conflict as the approved design requires. Worse, following that refusal's instruction to abort with Git removes the merge, after which give_up.rs:442-446 returns not_a_conflict before its AlreadyClean route. The applying operation is never closed or released; the offline escape is still missing, especially when configuration changes prevent ordinary resume. The new test an_installed_but_unrecorded_conflict_is_given_up starts from recorded_resolution_fixture and clears only phase/conflict_digest (give_up_tests.rs:534-540), retaining both records that this crash did not write. Please cover the genuine crash seam without either record, implement the approved prove-and-record recovery under the guards, and verify the safe manual-abort fallback can actually close it if proof is refused. Include changed/unreadable configuration so ordinary resume cannot hide the gap.

Verification: git diff --check main...HEAD passed. Through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, ran these exact library tests, each 1 passed, 0 failed, 0 ignored: repository::remote::sync::tests::give_up_cases::an_installed_but_unrecorded_conflict_is_given_up; repository::remote::sync::tests::give_up_cases::a_row_taken_after_the_judgement_leaves_git_untouched; repository::remote::sync::tests::unfinished_merge_observation_restart_records_the_installed_conflict_offline. Command form: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib <exact test path> -- --exact. No sandbox test was selected or skipped. The remaining finding is source-traced, not a claim that these passing tests reproduce it. Did not repeat broad green tests, run the regression suite or access CI. Changed no implementation or test file.

Next: implementer completes the real applying/crash recovery and adds targeted regression coverage, then returns for re-review. The person still checks CI before merge_approved.

— reviewer, Dijkstra