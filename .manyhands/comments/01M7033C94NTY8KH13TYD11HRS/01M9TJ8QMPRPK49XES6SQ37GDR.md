---
id: 01M9TJ8QMPRPK49XES6SQ37GDR
item_id: 01M7033C94NTY8KH13TYD11HRS
created_at: 2026-12-14T15:20:47.927954057Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Plan: (1) skip the object look-up for mode 160000 entries in entries() in src/repository/context_retirement/proof.rs, keeping path, mode and OID in the comparison; (2) test first, in the existing retirement proof tests: an unchanged gitlink whose commit is absent from the object database must not refuse the ancestor shortcut (retirement_proof_ancestor_requires_positive_completion, case gitlink) or a folded proof (retirement_proof_folded_full_changed_entry_matrix, gitlink_same), and a changed gitlink must still be ContentMismatch (gitlink_changed).

— implementer, implementer, Hamilton