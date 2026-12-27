---
id: 01MAPR0ZCGPFVJ2ESX68TW2SH9
item_id: 01M6GHWZ5CXXFC7YB3EVJ6Q4A7
created_at: 2026-12-25T14:00:25.484096039Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Fixed. A comment's pending synchronization is now listed with next_action resume exactly when operation resume would take it up as the comment's publication.

Change: new resumes_a_comment_publication in src/repository/mutation/bind/resume.rs, which asks found_comment, the read the resume itself makes (comment checkpointed and handed off, publication pending, not cancelled or fenced). read/status.rs remote_standing offers Resume for a comment's synchronization when it holds, and the doc at the old status.rs:313-315 now says so. A comment's row that resume would not take up still offers none.

Test: the acceptance case is mutation_replay resume::a_resume_of_a_comment_s_synchronization_is_the_comment_s_publication, which now asserts Resume in both the list and operation show for the comment's synchronization (it asserted None before) and that operation resume of that ID publishes (pending on its synchronization) without writing the comment again. Run alone by exact name: passes.

Review-ready checks, all in the worker with MANYHANDS_REQUIRE_SANDBOX=0 (no sandbox_or_skip test was reached by these targets that I can name; none reported as skipped):
- cargo fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain.sh, check-cli-no-gpui.sh: pass (after one cargo fmt commit)
- cargo test --locked --test e2e: 5 passed
- --lib repository::read: 97 passed; --lib repository::mutation: 227 passed
- read_boundary 20, read_comments 24, read_contract 75, read_credentials 25, read_items 96, read_relationships 19, read_repository 38, read_status 30, mutation_relationships 28, mutation_contract 53, mutation_replay 433, mutation_confirmation 192: all passed
- mutation_remote c4_resume_comment: 3 SSH cases passed; cli_remote c4_collaboration_resume: 2 SSH cases passed

Not run: the whole SSH targets, cargo check --all-features separately (clippy covers it), the branch's CI run (not visible to me). Out of scope, no follow-up needed.

Next: review.

— implementer, Hopper