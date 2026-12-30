---
id: 01MB1HZCSD7Q3RJVPFVZATJKGC
item_id: 01M8EAKJPNER2P0G9MS8V6187N
created_at: 2026-12-29T18:46:04.636926245Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start of the second round (implementer), after the review's R1-R3 (changes_requested). Plan: (R1) lookup_fenced, which the operation resume boundary and the comment route use, applies the carry predicate to a row with conflict history, keeping the plain generation fence for every other row; regression: a public Mutation::OperationResume after a key change and an outside repair, plus the comment route. (R2) replace remote_forgetting_fences, which an older build never writes, by a table remote_carried_generations: this build records each generation it advanced with the evidence carried; a conflict row is accepted only if every generation after its own is recorded, so an advance by an older build (or a forgetting fence, or a registry at migration) fails closed; regression: an old-writer URL-only fence (a generation advanced without a record) is refused. (R3) conflict show and the refusal check the current local configuration separately from carry eligibility: an unreadable configuration reads as not carried and offers conflict abandon, without writing; regression with a really invalid configuration file. Proof is each regression in carry_tests.rs and the public resume test, then the area's tests again at review-ready.

— implementer, Hopper