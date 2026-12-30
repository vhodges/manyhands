---
id: 01MB17JBMPWYSBQN6324918KRE
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T15:44:19.671397904Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Result of the owner's cleanup-resume test (comment 01MB13B7NS2JQ7WNNA8TH086JX), commit 4d1666e52. The scope question is reopened, so I am setting `waiting`.

**What I ran.** In `factory_close_tests::a_cleanup_stopped_after_the_primary_was_published` (now extended): a close cancelled after its checkpoint, a person's push to the ticket's published branch, the same request (answers `recovery_required`), then `operation resume` of the closure in the factory registry.

**What resume answers.** `recovery_required` again (outcome partial): checkpoint committed, integration complete, publication published, cleanup pending with `remote_context_changed`, discovery pending. The operation stays unfinished (same operation ID). The person's commit is kept: the published ticket branch still stands at it. So resume does not finish this cleanup; it stops again on the same moved branch. The skill's claim that `operation resume` "finishes it safely" was wrong for the case this ticket names, so I reworded it (it finishes the cleanup only if no person pushed to the published branch); `factory abandon-close` still answers `already_applied` for this close and `operation abandon` refuses closure records. Today nothing ends this operation short of the person's commit leaving the published branch.

**Wording (reviewer's minor).** The "no worker takes" claim now reads "when no agent's `take` names that status" in the skill (installed copy refreshed), the RFC and `src/factory/abandon.rs`.

**Options (owner's choice):**
1. `factory abandon-close` also ends a cleanup-only stop (closure published, nothing to merge): it marks the operation abandoned and leaves the clone's refs, the published branch and the person's commit alone. Cost: the ticket's branch and worktree are never removed by the close; the ticket is already closed on the published primary. Smallest change; it reopens the "published" refusal for the cleanup-only case only, and a push that may have published the primary stays refused.
2. Leave the scope as it is: document that a cleanup stopped by a person's push is ended by the person removing or merging their commit from the published branch, then `operation resume`. No code change; the operator has no verb of their own for this case.
3. Let `operation abandon` reach a cleanup-only closure record, as it reaches a `context cleanup`'s. This changes the recovery contract of `operation abandon` that the owner declined on 2026-12-27.

I recommend 1. Tests that ran on this tree: `factory_close_tests` (2 passed, including the extended row), `skills::tests::installed_skills_of_this_repository_match_the_published_set` (passed), fmt clean. The full review-ready checks are not rerun until the scope is settled.

— implementer, Hopper
