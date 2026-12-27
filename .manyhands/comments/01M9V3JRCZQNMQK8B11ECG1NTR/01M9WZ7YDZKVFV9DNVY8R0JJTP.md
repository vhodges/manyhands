---
id: 01M9WZ7YDZKVFV9DNVY8R0JJTP
item_id: 01M9V3JRCZQNMQK8B11ECG1NTR
created_at: 2026-12-15T13:46:02.382348854Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Answer read (comment 01M9WYWTQ3DHS0D0Y25N48S02T): fetch failure skips, comment add only, ref-only fetch, skip with no remote.

Plan:
1. Add RepositoryService::refuse_remotely_closed_ticket (src/repository/remote/sync.rs): ref-only exact fetch of the primary under the scoped action fence with no reservation, then read the ticket's closure at the fetched tracking ref; TicketClosed only when it holds one; any fetch failure or no publication remote skips.
2. Add a Session method for it and call it from the comment add binding (src/repository/mutation/bind/comment.rs) before submit, for new (non-restart) ticket requests, answering ticket_closed before any commit.
3. Tests (library, RemoteWorld local remote, no SSH): comment add on a ticket the remote main shows closed answers ticket_closed with the branch tip unchanged and no comment file; open remote main still saves; no remote still saves.

— implementer, implementer, Hopper