---
id: 01MB4FZ0KR1GX1DZZA4R0WV3ZQ
item_id: 01MB3M6MRDK9Q913J1YCKW0RG2
created_at: 2026-12-30T22:08:38.703744535Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Start (status already implementing; base main b0ec7bff0). Plan: (1) a shared library helper, src/repository/read/conflict_sides.rs, gives each side's newest change to a path since the merge base (author as Name <email>, committer time as RFC 3339 UTC to the second) by walking the side's tip with the other side's tip hidden, counting a commit as having changed the path only when its entry differs from every parent's, so a merge that only brings in the other side's version names no author; and the merge base. Test: one table (two authors, a side whose tip merges the other, resolving merge, no merge base, same author). (2) ConflictDto gains merge_base, ConflictPathDto gains local_change and incoming_change; LocalContextSyncInspectionDto gains merge_base, its entries gain context_change and primary_change; new schema conflict_side_change.schema.json; the three schemas, the goldens and cli-contract.md updated as an addition within v1. Test: the goldens (cli conflict_show_ok, read conflict_show_*, local_context_sync_inspection, context_show_local) plus c4_conflict_read_canonical. (3) Desktop: ConflictModel keeps the changes and base; SideLabels gives "Yours · {name} · {time}", "{first name}'s · {name} · {time}" (as 2g shows), "Keep {first name}'s", and the plain words for the same author or a missing side; the Git line gains base. Test: model tests in desktop/model/conflict_tests.rs and the handoff test; design 05 "As built" updated.

Decisions: the first name is the possessive in the theirs header and button, as frame 2g draws it, with the full name beside it; times show as HH:MM local time. A settled conflict (no live inspection) has merge_base null.

— implementer, Hopper