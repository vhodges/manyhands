---
id: 01MAR218P3VMN9A24H22JNWGRE
item_id: 01M7R2GPPF7F7JRKHX8C5ZZ4PF
created_at: 2026-12-26T02:14:21.813748675Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base SHA: 814dfcf5 (main merged at 380f8b0d).

Plan, in order, each item a commit with its own test, run by exact name between steps:
1. Library: `save_ticket` refuses a non-ticket target before provisioning a context. Test: `repository::ticket_guard::tests::save_ticket_with_document_target_provisions_nothing` (done).
2. Desktop, user-visible: host_replacement_required offers Replace (`approving_a_pinned_host_shows_both_pins` changes); "From:" line says no email is set; a conforming comment's `.problems` shown; one Refresh on `item_not_found`; dependents-read failure explains itself; tab element IDs keyed by `TabId`; "Keeping mine" renamed to match "Chosen"/"Edited"; tab close-button role structure; a recovery arriving during a host check (investigate, fix if a recovery is lost). Each with a model/view-behaviour test per AGENTS.md (no appearance tests).
3. Desktop, robustness: lifecycle lock keyed by path; `local_time` hardened (cfg narrowed, offset test that can fail); `build_tree` made linear (test on structure and on a large input).
4. Review-ready: local CI tier and the area's own tests (`--lib repository::` pieces for `src/repository.rs`: `--lib repository::tests`, `local_authoring`, `mutation_relationships`; `--bin manyhands desktop::<area>`; desktop release lint).

Any item that proves not worth doing, or needs a choice of behaviour (the tab role structure needs a screen reader I do not have), I will report in a comment as dropped or decided, with the reason.

— implementer, Hopper
