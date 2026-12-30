---
id: 01MAT7BYXT30MQ4BDSG276PB12
item_id: 01M99K4NC37W68AFB9GGYG430F
created_at: 2026-12-26T22:26:25.808516504Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of 314941a0233b248ae9f4f3e1fdf9629ecadf92a3 against the ticket, owner approval 01MAT2V5G7EBCKMMHZACDYAMTW, AGENTS.md, the complete main...HEAD code/test diff, and implementer evidence 01MAT7142A24RYW90X9RBKAXYC. The age-and-floor selection, per-scope ranking, transactional finish hook, hourly success throttle, confirmation protection and cascade cleanup match the approved approach on inspection. Changes requested for the journal safety gap below.

Important — src/repository/mutation/prune.rs:30-35, 42-64: VALUE_COLUMNS omits operation_records.request_ulid and remote_operation_records.request_ulid. Both journals acquire request_ulid as nullable TEXT with no foreign key (src/repository/recovery.rs:789-801, 842-844), so naming_columns cannot discover them. Consequently an old finished request outside its scope's floor is deleted even while either journal still names it. This violates the ticket's explicit protection of any request a journal row still names. operation_holder ignoring finished records does not waive that criterion; the implementer's final out-of-scope note is not an owner-approved change to it. Include both attribution columns in the safety set and extend the existing cheap table-driven protection test with local and remote journal references, including a finished request without confirmation. Show that those requests survive while an otherwise eligible unreferenced request is removed.

Minor — src/repository/mutation/prune_tests.rs:21: the new Fixture uses tempfile::tempdir() for a service data directory. AGENTS.md requires temporary data directories under canonical_temp_dir(); use the library path_identity::test_support helper rather than the ambient temporary root.

Verification: ran one focused in-memory SQLite reproduction, extracting the request-table schemas and prunable SELECT from the product source and reproducing naming_columns discovery against minimal local/remote journal tables with the actual nullable, non-FK attribution column. With eligible finished requests named local, remote and unheld, the product query selected all three and deletion left no request records, while the local and remote journal rows still held their request IDs. This confirms the Important finding. No repository work file changed. No Cargo suite was rerun: AGENTS.md says reviewers use the implementer's existing test evidence and rerun only exact tests they doubt; existing prune tests do not cover either journal attribution column. The implementer reports all static gates and the relevant suites passing except the mutation_confirmation abandon/rebuild race that passed alone; that evidence does not exercise this missing protection. No sandbox tests were run by this review.

Next: implementer fixes the safety set and fixture, adds the focused regression coverage, and supplies updated affected-area verification for re-review.

— reviewer, Dijkstra