---
id: 01MASY7AFXRGWNX15NVWAX85PZ
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-26T19:46:11.877937952Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Question before I implement (no code changed yet). I read the sync path: `repo sync` against an empty remote reaches `plan_clean_integration` (src/repository/remote/refs.rs) with no remote main and answers `PrimaryMissing` -> `invalid_configuration`, after the `fetch_observed` checkpoint has been recorded; the first poll reports `history_unknown` because the primary has no publication-history evidence (only contexts have `NeverPublished` / `ObservedPublished` / `HistoryUnknown`).

The ticket's first want has two designs, and it is a choice of behavior, so I am asking rather than guessing:

A. Publish. A sync that finds no remote main pushes the local main as a first publication. For this I would give the primary the same publication evidence contexts have (new state recorded when a poll or fetch sees main, so a main that was seen and later deleted stays `remote_branch_deleted`-style refused and is never recreated silently), and teach the plan, the push-absence boundary and the pull-only path about a create-from-nothing push. This is a new mechanism touching remote/sync.rs, state.rs (a schema migration), poll.rs and the push decision, plus both skills.
B. Plain answer. Keep refusing, but make `repo sync` and `poll once` answer with a distinct code naming the person's step (push main with Git), and make the refusal end its operation so nothing `fetch_observed` is left behind. Smaller; Cycle 01's journey would still push with Git.
C. A hybrid: publish only when the primary has never been seen on this remote (no tracking ref, no poll history) and refuse otherwise; the 'never seen' test is a weaker form of A's evidence.

Which do you want? I recommend A or C if the person must never need Git, and C if you want the least new state. Either way the e2e new_repository journey changes as the ticket asks.

— implementer, Hamilton