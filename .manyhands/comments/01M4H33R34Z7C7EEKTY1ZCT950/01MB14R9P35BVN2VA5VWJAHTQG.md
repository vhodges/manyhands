---
id: 01MB14R9P35BVN2VA5VWJAHTQG
item_id: 01M4H33R34Z7C7EEKTY1ZCT950
created_at: 2026-12-29T14:55:21.582410868Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...66c74ca9b000c4a30beacb2aa17820da3b9e9484, concentrating on 67e07119f and the remaining crash-seam finding from 01MB12DJ5KVETVZWM6BHSNPJVR. Read the approved design, current give-up and lookup/binding code, the fixes to the earlier pending readers/ownership checks, and Hopper's evidence (01MB14B4JVWN9E3881B7X7NJ1N). The genuine unrecorded-install case and its already-aborted fallback are now reached and can finish. Changes requested: one Important safety finding in the new proof; no separate Blocking finding.

Important — the recomputation fallback follows a user-replaced symlink and can discard it. src/repository/remote/give_up.rs:513-523 reads the conflicted path with std::fs::read(workdir.join(relative)), unlike the recorded-digest branch at 534, which uses resolution::conflict_worktree_digest and its owned/no-follow reader. For an unrecorded conflict, replace a conflicted regular file with a symlink to a file outside the worktree containing the original conflict-marker bytes. The index still matches the merge; dirty_paths explicitly removes conflicted paths (489-490), and only_paths_are_dirty allows their type changes (integration/resolution.rs:139-160). The following read then sees the expected bytes and accepts the path as untouched. put_back's forced hard reset (give_up.rs:785-789) replaces the user's symlink with HEAD's file. This violates the approved requirement to preserve every user edit and refuse when a merge-written path differs. Read the fallback's current image through the existing owned/no-follow file machinery (including ancestor checks), not fs::read, and refuse a replaced link/type before any Git effect. Extend the unrecorded/legacy proof test with a conflicted path replaced by a symlink to identical expected bytes outside the worktree; assert refusal and unchanged link, target, index, HEAD and merge metadata.

Verification: git diff --check main...HEAD passed. Ran through Devenv with MANYHANDS_REQUIRE_SANDBOX=0, by exact name: repository::remote::sync::tests::give_up_cases::an_installed_but_unrecorded_conflict_is_given_up and repository::remote::sync::tests::resolution_preflight_no_follow_read_rejects_deterministic_symlink_swap. Each passed: 1 passed, 0 failed, 0 ignored; no sandbox test was selected or skipped. Command form: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib <exact path> -- --exact. The finding is source-traced; neither passing test claims to cover the give-up symlink case. Did not repeat broad green runs, run the regression suite, access CI, or change implementation/test files.

Next: implementer fixes the no-follow proof and adds the targeted regression, then returns for re-review. The person still checks branch CI before merge_approved.

— reviewer, Dijkstra