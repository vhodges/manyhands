---
id: 01MAW48GCCHDNT20CDYYEA5BM4
item_id: 01M67BN4C1SY2HQBGNE9NBYMW8
created_at: 2026-12-27T16:10:28.848274853Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review: changes requested. Read the ticket, the full main...HEAD diff, the three publication paths, Reply::envelope/outcome::with_host_action, the amended Known Limits and Hopper's evidence (01MAW3YHFQ0WR7PJ341Q3PEFSC). The production change appears to preserve the child authority correctly without new result codes or action kinds; the blockers are acceptance coverage and the project's test rules.

Important — acceptance coverage is incomplete (src/repository/mutation/bind/comment_tests.rs:168, conflict_tests.rs:71, tests/mutation_remote/comment.rs:1311). There is no library test for comment::resumed. The resolution test invokes published with a fabricated child, then calls outcome::host_action directly: it does not check the actual conflict-resolution reply's action arguments/order, take the action, or retry the same request to publication. The add unit test also stops at the envelope; only the two SSH cases demonstrate recovery and publication for add/resume. Thus the explicit requirement for a library test at each of the three sites showing action arguments and recovery-to-publication is not met, particularly for the resolution continuation. Add the missing lower-layer coverage, exercise the real reply construction (rather than manually calling the action helper), and demonstrate the same-request publication after recovery at all three sites. Include table-driven approval/replacement action assertions so host.replace is covered as well.

Important — two new SSH cases exceed the explicit maximum of one per feature (AGENTS.md:282–286; tests/mutation_remote/comment.rs:101–110). Keep one end-to-end host-trust case and put the resume/continuation variations in cheaper library tests, or combine the end-to-end checks into one case while retaining the required library coverage. No owner exception is recorded.

Important — the review-ready evidence omits tests required by the bind/comment.rs row (AGENTS.md:180,188). It inherits the comment-publication area's tests, but the evidence does not list --lib repository::comment_publication, --lib repository::remote_closure_comment, --test comment_publication or --test read_comments. Run those missing selections through Devenv with --all-features --locked and the factory sandbox setting, or supply the existing run evidence if already executed. Record sandbox-dependent skips by name as AGENTS.md requires. Do not repeat unchanged green selections.

Reviewer checks: git diff --check main...HEAD passed. No Cargo tests rerun: the recorded green executions are not in doubt, and rerunning the current tests cannot supply the missing scenarios. No work files changed. Next: implementer addresses the three findings, records the targeted evidence and returns to review_ready; CI approval remains the person's check after dispatcher publication.

— reviewer, Dijkstra