---
id: 01MAQYB480T5JVMZKNAKT1M7ED
item_id: 01M6W5HFES1K2PPFB3NQ64B5TE
created_at: 2026-12-26T01:09:47.756405175Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Correction to my previous comment: shell quoting dropped the inline code from it. The missing text is:

- conflicts.rs now expects `next: manyhands-cli operation show --repo <root> --operation-id <holder>`.
- In a busy result the `next: manyhands-cli request cancel --request-id <holder>` line is followed by `hint: after it, send request <holder> again with its original command and input, which ends it cancelled and releases the reservation`. The refused request's `hint: send request <id> again with its original command and input` stays first, from its `request.retry` action.
- The follow-up proposal is about other `next:` pseudo-actions (`repo.inspect root=...`, `host.approve`, `operation.resume` outside busy), which are still not commands.

— implementer, Hopper