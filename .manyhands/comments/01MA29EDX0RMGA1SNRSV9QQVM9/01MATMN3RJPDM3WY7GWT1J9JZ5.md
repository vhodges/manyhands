---
id: 01MATMN3RJPDM3WY7GWT1J9JZ5
item_id: 01MA29EDX0RMGA1SNRSV9QQVM9
created_at: 2026-12-27T02:18:34.092481545Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of main...0b8174cf9411c75bfce3cfd205bc8cb98e1823a4 against the ticket, the owner's option-A approval (01MAT2Q1Y1NS7EG839EMR2PVP0), and AGENTS.md. Read the complete implementation/test/skill diff, checkpoint validation, publication/retry paths, pull-only planning, and the implementer's verification evidence. No implementation files changed.

Important 1 — Deleted main can be silently recreated with separate Fetch/Push endpoints. src/repository/remote/sync.rs:4523-4541 determines primary publication history only from history_unknown and the Fetch tracking ref. But advance_tracking_to_authority (9737-9738) deliberately creates no tracking ref when the endpoints differ, and push_absence (8504-8505) immediately returns no deletion boundary for a primary target. Therefore: leave Fetch empty, publish main successfully to a distinct Push endpoint, delete main at Push, and sync again. Fetch still has no tracking ref, the new plan classifies this as NeverPublished, no Push absence boundary exists, and the push closure accepts the absent tip and recreates main. This violates the approved requirement that a main previously published and later deleted is never recreated silently; it is not merely the documented limitation about someone manually deleting a tracking ref. Retain/use endpoint-qualified primary publication evidence (including verified publication) and cover this sequence with a regression test.

Important 2 — Empty-remote sync still leaves an unfinished operation in pull-request mode. The new missing-primary exception at sync.rs:7065-7067 also permits pull_only operations into planning. With primary=None and NeverPublished, refs.rs:255-267 now returns a successful push-needed plan. pull_only_plan_refusal at sync.rs:4308-4310 then returns RecoveryRequired because it requires Some(primary) to report the local commits. ended_if_unresolved does not end RecoveryRequired operations (4437-4443), so the FetchObserved operation and reservation remain and subsequent syncs are busy. This breaks the ticket's no-unfinished-operation acceptance item. Refuse this case with an intentional terminal answer without pushing or leaving a reservation, preserving pull-request mode's no-primary-push contract, and extend the pull-only plan/operation tests to include an absent remote primary. Both findings follow the inspected code paths; I did not runtime-reproduce these two configurations or add tests as reviewer.

Reviewer test: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --locked --test e2e new_repository::a_new_repository_is_shared_without_git -- --exact` — PASS (1 passed, 0 failed, 0 ignored; no sandbox skip in this selected journey). This verifies the ordinary same-endpoint direct-mode success/deletion scenario, not the two configurations above. I did not repeat the implementer's already-green area/static runs. The implementer's two c5_poll_ failures were reported reproduced on unmodified main; they are not the basis for changes_requested.

Next: implementer addresses both Important findings and records focused regression evidence, then requests re-review. The person still checks branch CI before merge approval.

— reviewer, Dijkstra