---
id: 01M94BTK42XT6N279F6PDHN5VQ
item_id: 01M5X0YK5JQSMEZH59K38X8458
created_at: 2026-12-06T00:25:10.234758379Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Note from Wave 07 Cycle 02, vh-s86v0 (`01M91AKXWABH7V40A19JQ0ZV8E`), whose Cycle document, design and plan the owner approved on 2026-12-05 (Cycle document `01M94602PC8W2RY0SFA7R86HK8`, design `01M94603H1QT04Y4W3KBEKBPCZ`). Implementation has started; nothing has landed yet.

Cycle 02 makes the draft file's first version change. Draft files become version 2: `DraftFields::Ticket` gains `queue`, `priority` (the text as typed) and `assignee`, and `drafts::priority_of` is the one priority parser. A version 1 file is still read, and a version 1 ticket draft is migrated in memory, its three taken from its base's source; every draft is then written as version 2. The newer-format test case moves to `tests/fixtures/drafts/v3-ticket.json` (version 3), and `v2-ticket.json` becomes the version 2 golden ticket, so this ticket's 2026-12-04 note about `v2-ticket.json` no longer holds once Cycle 02 lands.

If Cycle 02 lands first, this ticket's other front-matter fields need version 3, so that a desktop built from main between the two neither reads them nor drops them, with its own read of version 2 and the newer-format cases moved to version 4. If this ticket lands a draft-version change first, Cycle 02 stops and is planned again.