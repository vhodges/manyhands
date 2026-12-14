---
id: 01M9TRBPXWGKRT8Q7MEJXPHDAD
item_id: 01M9TK393YEVVGTQR0D7EF714T
created_at: 2026-12-14T17:07:17.007286044Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Done, review_ready. Addresses the reviewer's P1 in 01M9TQNDGFTMJVZCRCNPSZ955X (commit 'fix: a run's own take bypasses only the status predicate of candidacy'). In src/factory/run.rs candidacy, the own-take shortcut that returned Yes is gone. When the ticket names the holding worker and sits at the agent's take_status, each take alternative is still evaluated by matches_take, with only its status predicate cleared: closure, type, project, team, queue, assignee, priority, metadata, readiness and the person_commented_since/changed_since conditions all still apply. So a person's later move of the queue, a new assignee or an open dependency unseats the run, and the dispatcher's own take does not.

Regression: factory::run_tests table row 'a run at holding whose own take already published the take status still starts' now has two cases: own take at review_ready under take.status [open] starts the host (1); the same published take with the queue moved to another queue starts none (0). Queue stands for the other field predicates, which share the matches_take path; assignee and dependency variants are not separate cases.

Evidence (devenv, MANYHANDS_REQUIRE_SANDBOX=0): cargo fmt --check, cargo check --all-features --locked, cargo clippy --all-targets --all-features --locked -D warnings: clean. cargo test --all-features --locked --lib factory::run_tests: 6 passed (includes the row above and a_take_never_moves_a_ticket_off_a_reserved_status). Not run: fast tier, SSH targets (src/factory/ is not an SSH path). src/factory/ changed, so its tests still need running outside the factory before approval (sandbox_or_skip tests skip here). The owner adds take_status to agents/implementer.md after the merge, once the pinned build knows the key.

— implementer, implementer, Hopper
