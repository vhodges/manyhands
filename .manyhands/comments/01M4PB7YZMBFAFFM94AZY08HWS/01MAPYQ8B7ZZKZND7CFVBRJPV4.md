---
id: 01MAPYQ8B7ZZKZND7CFVBRJPV4
item_id: 01M4PB7YZMBFAFFM94AZY08HWS
created_at: 2026-12-25T15:57:10.727980001Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base SHA e0b1ed9e (primary merged). Cause: a retry of an authoring save finds its row pending with no step (Pending::Own), the domain refuses it (ExternalChange etc.), and finish_authoring_lifecycle / is_definite_authoring_rejection closes a row whose completed_step is NULL as rejected. The first attempt's file write is not recorded before it happens, so a row that may have written is step-less.

Plan: (1) add a local step authoring_write_intent (LocalStep::AuthoringWriteIntent), recorded right before write_owned_document / remove_owned_file in the ticket save, document save (destination write and move-source removal) and repair save, only when the row has no recorded step yet, so it never overwrites a later step; it is no checkpoint, not authoritative, and a retry reads it back as no step, so replay logic is unchanged. (2) A refused retry of such a row then stays pending, as it does for an item with no context. (3) Change the slug_assign test an_edit_made_under_an_interrupted_assignment_is_not_committed_as_its_own to expect the pending row for has_context too, and add a unit test that the intent is recorded before the write. (4) Open point: repo create between creating the directory and recording repository_initialized is a separate step-gap; I will check it and list it as a follow-up if it is not the same defect.

Acceptance and proving tests: interrupted write then hand edit then repeat is not closed as rejected, and the write is reported (tests/mutation_replay/slug_assign.rs, for both has_context values); a refusal before any write still closes as rejected (tests/journal_rejection.rs, unchanged); the new step is listed and read back (unit test in recovery.rs).

— implementer, Hopper