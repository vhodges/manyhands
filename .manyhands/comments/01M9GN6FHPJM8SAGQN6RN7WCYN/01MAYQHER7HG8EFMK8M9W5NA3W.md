---
id: 01MAYQHER7HG8EFMK8M9W5NA3W
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-28T16:25:36.241792913Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addressed the reviewer's findings 2 and 3 (commit 341ab9126); findings 1 and 4 need the owner, so I set waiting.

Done.
- Finding 3 (request binding): the store's owed close now yields its RequestId with the tips. The library takes the request and ends only an operation that request began (its link in `request_operations`); any other unfinished close of the ticket answers a new refusal `Foreign` (CLI: external_change) and nothing changes. Test row `an unfinished close that is not the request's` (an unfinished close, then a second request blocked by it: abandon under the second refuses, under the first ends it).
- Finding 2 (interrupted reset): a worktree is now dirty only at a path that matches neither the commit the ref stands at nor the commit it moves to, so a checkout done before the ref moved is finished by the same abandon, and a person's edit still refuses. Test row `a reset interrupted between checkout and ref move` (checkout of both targets without the ref move, ticket branch and primary); it fails when the check is reverted. A checkout interrupted midway also passes, per path. The keep-at-start return needs no change: the ref moves after the checkout, so a ref already at the start means the reset completed.
- The abandon tests now live in `factory_close_tests` (real request path), replacing the five rows of `tips_tests`, which had no request records.
- Run: `--lib repository::mutation::bind::factory_close_tests::a_factory_close_abandoned`, `--lib factory::abandon_tests`, `--lib repository::closure` (310 passed), clippy all-targets clean, fmt. Not yet rerun: the rest of the review-ready regime, which I will do once the two points below are settled.

Need the owner.
- Finding 1 (published cleanup stops). Decision 6 said all stops after the checkpoint. A close that reached the published primary and stopped only in its cleanup (a person's push to the ticket branch) is today refused as done. Options: (a) narrow decision 6 to stops before `published`: for a cleanup stop `operation resume` already is the safe way, since nothing is left to merge, and the verb keeps answering already_applied/refusing with a pointer to it; (b) let the verb end the cleanup operation too: mark the record abandoned at its published-or-later step, leave the published closure, the published branch and the local branch and worktree as they are, and withdraw the notice. I recommend (a): (b) leaves a closed ticket's local branch and worktree with no command that removes them, and a record that says abandoned for a close that did publish. Which?
- Finding 4 (re-approval). Decision 4 asked that the verb set the ticket back to a status, and left the status open. I did not write one, because a status write by the verb is a commit on the clone's ticket branch ahead of the published tips, undoing the reset. The dispatcher's own approval check already voids an approval when the primary moved after it, so a ticket back at the published tips with `merge_approved` is checked again on the next close rather than merged blindly. Options: (i) no status write, as built, with the docs saying so; (ii) the verb commits a status (which: review_passed, changes_requested, or other) on the clone's ticket branch after the reset, and the person sets merge_approved again on the published branch. I recommend (i). Which?

Once you answer, I will finish (docs, the remaining tests, the review-ready regime) and set review_ready.

— implementer, Hamilton