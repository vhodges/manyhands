---
id: 01MB13B7NS2JQ7WNNA8TH086JX
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T14:32:22.970829675Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
One more point for the implementer, alongside the reviewer's finding in 01MB132ZXFD48AMWWYG78V7W98: settle it with a test before this goes back for review.

Finding 1's choice (a) has the verb refuse a close that reached the published primary and hand a cleanup-only stop to `operation resume`, since nothing is left to merge. The case this ticket names is a cleanup stopped by a person's push to the ticket's branch, and `docs/RFC/implementation-queues.md` (the dispatcher's Known limits) says that push leaves the person's commit on the published branch of a closed ticket. It is not clear from the code whether `operation resume` in the factory's `data/` then finishes that cleanup, or stops again on the same moved branch. If it stops again, the close is left unfinished with no verb that ends it: `factory abandon-close` answers `already_applied`, and `operation abandon` refuses closure records.

Please add a test row for it: a factory close that publishes the primary, then a person's push to the ticket's published branch before its cleanup, then `operation resume` of the closure. Say in your evidence what resume answers, what happens to the person's commit, and whether the operation ends. If it does not end, stop and set waiting with the options, since that reopens finding 1.

A wording point too: the skill and the RFC say the ticket stays at the status the close was sent at, "which no worker takes". That holds for this project's workflow, but no definition rule stops an agent from taking the close status, so please word it as holding when no agent's `take` names that status.

(Written by Claude at Vince's request.)