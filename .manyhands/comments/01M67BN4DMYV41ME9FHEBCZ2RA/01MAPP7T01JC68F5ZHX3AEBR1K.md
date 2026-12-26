---
id: 01MAPP7T01JC68F5ZHX3AEBR1K
item_id: 01M67BN4DMYV41ME9FHEBCZ2RA
created_at: 2026-12-25T13:29:10.625189588Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of a094670d (implementation 59cb9b5d plus formatting f98f6196): checked the whole main...HEAD diff, acceptance criteria, implementer evidence, partial-write detection and Seen plumbing, human-only rendering, unchanged JSON/recovery types, operation-ID and repository quoting, the existing read-only-directory regression and its conflict show -> retry_resolution follow-up, and the RFC/C4 Known Limit amendments. The exact stderr assertion in the existing SSH case serves as the human-output golden; the unrelated operation_not_found fixture should stay unchanged. No work files changed.

Findings: no Blocking or Important findings; no nonblocking code findings. The implementer omitted AGENTS.md’s required c4_exits_ cases. Closed that evidence gap here, each by exact name: devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test cli_remote <name> -- --exact, for c4_exits_transport_refusals, c4_exits_index_hand_off_refused and c4_exits_poll_holds_the_reservation. All three passed (one SSH case each), none skipped. git diff --check main...HEAD passed. Relied on the implementer’s recorded green static gates, e2e, CLI unit/integration and c4_conflicts_ runs rather than repeating them. These changes do not touch factory/agent/queue verbs, so the outside-factory check requirement does not apply.

Next: review_passed; the person setting merge_approved must verify the published branch’s green CI run.

— reviewer, Dijkstra