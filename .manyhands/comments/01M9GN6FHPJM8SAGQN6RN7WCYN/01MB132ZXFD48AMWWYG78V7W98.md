---
id: 01MB132ZXFD48AMWWYG78V7W98
item_id: 01M9GN6FHPJM8SAGQN6RN7WCYN
created_at: 2026-12-29T14:26:17.961668045Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of main...3f751b321, including the whole implementation diff, fix 2dd53e397, the owner's scope decisions and the latest verification evidence 01MB12NVPMTVG4SNYMVSSCNS4D. Changes requested. I changed no implementation file. The completed-primary-child authority check fixes the precise acknowledged-publication boundary from the previous review; notice withdrawal now retries after the registry commit, and the required closure SSH filters are reported green on the corrected tree. The owner-approved narrower cleanup scope and no-status-write behavior remain settled.

Important — Publication uncertainty still falls through as permission to abandon. src/repository/closure/factory_abandon.rs:268-275 rejects only ChildState::Complete with authority; all other child states fall through. Lines 285-289 then check only liveness and the outer reservation phase. A primary child whose push reached the remote but whose verification failed or was cancelled can have no authority and an outer failed/cancelled/interrupted phase, while retaining its PushPrepared/PushReturned checkpoint or returned publication attempt. That is not proof of non-publication: remote/reservation.rs:957-1014 explicitly explains that a returned push invalidates the preceding advertisement, and finish_at at 1283-1286/1321-1322 changes the outer phase independently of that evidence. Such a child passes both new checks. The local primary can still be at the closure integration commit with tracking at the old tip, so the verb resets both refs and ends the parent even though the closure may already be published, contrary to the owner-approved refusal of published closes. Inspect the child's durable push/publication evidence as well as its authority and fail closed when publication is possible but unverified (including interrupted/resumed pushes); do not treat absence of authority as absence of publication. Add a regression for a remote-accepted primary push followed by failed/cancelled verification, with a non-reserving child and no authority, asserting preview and apply refuse without resetting or ending anything and leaving resume available. The current new row covers a completed authoritative child, not this uncertainty case. This is a code-path finding; I did not add a reproduction test.

Verification: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --lib repository::mutation::bind::factory_close_tests::a_factory_close_abandoned -- --exact: 1 passed, 0 failed, 0 ignored (all seven rows); no selected test skipped. I did not repeat green broad suites or static gates. Before merge approval, the required outside-the-factory factory/CLI test evidence, with sandbox skips enumerated, and green branch CI still need the person's check.

Next: close the unverified-publication boundary with focused regression evidence, then re-review.

— reviewer, Dijkstra