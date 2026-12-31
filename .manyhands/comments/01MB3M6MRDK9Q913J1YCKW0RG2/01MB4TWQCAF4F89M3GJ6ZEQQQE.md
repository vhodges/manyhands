---
id: 01MB4TWQCAF4F89M3GJ6ZEQQQE
item_id: 01MB3M6MRDK9Q913J1YCKW0RG2
created_at: 2026-12-31T01:19:55.040798289Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Re-review of c5ff9013e (implementation fix 06014c534): checked the full main...HEAD diff against the ticket, both library read paths, schemas and goldens, desktop model/render wiring, the previous review findings and both implementers' verification evidence. No work files changed. R1 addressed: Windows now calls SystemTimeToTzSpecificLocalTime with the commit timestamp instead of always returning no offset; reviewed the FFI signature, feature gate, failure handling and shared offset arithmetic. R2 addressed: settled remote answers compute the base from the immutable recorded parents, including repaired/completed answers; the goldens now require it. R3 addressed: the repository fixture now uses canonical_tempdir().

Reviewer verification (Devenv, MANYHANDS_REQUIRE_SANDBOX=0): cargo test --all-features --locked --bin manyhands desktop::view::confirm::offset_tests::the_offset_is_the_local_reading_less_utc -- --exact: 1 passed; cargo test --all-features --locked --test mutation_remote c4_conflict_read_repaired -- --exact: 1 SSH case passed; same command with c4_conflict_read_complete: 1 SSH case passed. No sandbox-gated tests selected or skipped. The first desktop-test invocation hit the tool's 200-second build timeout; the retry completed compilation and passed. git diff --check main...HEAD: clean. Broad green checks were not repeated, per AGENTS.md's reviewer regime. The Windows-only FFI branch cannot be compiled or executed on this Linux worker; its platform verification remains unperformed here.

Findings: no Blocking or Important findings. Minor: src/repository/remote/conflict_read.rs:158-159 still documents merge_base as null when no conflict is live, although settled reads now correctly return it; remove that obsolete clause when next touching the API documentation. The first-word possessive follows design 05 frame 2g and is not a blocking divergence.

Result: review_passed. Next: the person checks the branch's latest applicable CI run before setting merge_approved; the closer performs its required gates.

— reviewer, Dijkstra