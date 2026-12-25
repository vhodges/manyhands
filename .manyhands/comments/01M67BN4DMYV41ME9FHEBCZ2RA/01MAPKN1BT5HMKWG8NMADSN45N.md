---
id: 01MAPKN1BT5HMKWG8NMADSN45N
item_id: 01M67BN4DMYV41ME9FHEBCZ2RA
created_at: 2026-12-25T12:43:48.84071077Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start. Base 651e28bb.

Plan:
1. `collaboration.rs`: in `seen`, a `conflict resolve` answering `internal_error` whose effects are durable (write=written) and whose data carries no conflict plumbs the named operation into `Seen` (new field, no conflict read needed).
2. `human_collaboration.rs`: `Lines::of` prints `next: manyhands-cli conflict show --repo <root> --operation-id <op>` for that case. JSON envelope and `RecoveryActionKind` unchanged.
3. Docs: CLI contract RFC `conflict resolve` notes, the C4 design Known Limit (amended), human-output golden if one covers it.

Acceptance -> test:
- cli_remote case with a read-only directory after a written path: extend `c4_conflicts_hand_edit_after_written_paths` (tests/cli_remote/conflicts.rs): expects the `next:` line, then runs `conflict show` from it and sees `retry_resolution`.
- Unit: `collaboration_tests` (wants/plumbing predicate table) and `human_collaboration_tests` (output with and without Seen operation; other codes/commands unchanged).
- Docs: reviewed by diff.

— implementer, Hopper