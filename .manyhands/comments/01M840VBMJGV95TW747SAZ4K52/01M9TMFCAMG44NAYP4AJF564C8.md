---
id: 01M9TMFCAMG44NAYP4AJF564C8
item_id: 01M840VBMJGV95TW747SAZ4K52
created_at: 2026-12-14T15:59:39.401699295Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of main...d9961f70: no Blocking or Important findings. Checked the ticket, all comments, the owner's Option B decision (01M9TK56NQ2KFF5EP556P53N62), the complete source/test diff, Table A, and the implementer's verification evidence. The store snapshot and presented_problems now share Presentation::place_problem; own-worktree suppression uses stored item IDs consistently, and missing referenced contexts fail rather than pass through. DirtyContexts is reused on item/comment reads. Discovery guidance remains byte-for-byte unchanged, and transient SQL uses its shared wording constants as authorized; this is not code-only matching. No schema, golden, result-code or public output changes found.

Minor, non-blocking: src/repository/read/items.rs:2927-2928 still builds Presentation twice in a single list_items read: stored_items and stored_problems -> presented_problems each call Presentation::read, repeating both the configuration and contexts queries. index_status now shares it correctly. substitute_observed also remains a direct presents_item_contexts caller (:940), so the earlier checkpoint's single-caller claim is too broad. Suggested follow-up: pass one Presentation through the remaining combined reads.

Verification: git diff --check main...HEAD passed; worktree clean. No Cargo tests rerun: no specific correctness doubt justified repeating green tests under AGENTS.md's reviewer policy. Reviewed evidence reports all-feature check/fmt/clippy clean, read_items 93 passed, read_comments 24 passed, read_repository 38 passed, read unit tests 96 passed, context_index_tests 8 passed, whole_refresh_tests 11 passed, discovery 58 passed, and the transient SQL case passed. No SSH-path changes require an SSH target.

Next: review_passed; owner approval and closer checks remain.

— reviewer, reviewer, Dijkstra