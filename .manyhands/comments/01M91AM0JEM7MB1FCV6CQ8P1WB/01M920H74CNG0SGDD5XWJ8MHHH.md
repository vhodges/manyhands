---
id: 01M920H74CNG0SGDD5XWJ8MHHH
item_id: 01M91AM0JEM7MB1FCV6CQ8P1WB
created_at: 2026-12-05T02:29:06.904900271Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Checkpoint after Task 5, 2026-12-04. Tasks 1 to 5 are complete, each with an independent task review (no Critical or Important findings); the ledger records every test run, red run and ruling.

Commits: Task 1 7dba3fce (the registry column, migration and read); Task 2 1a274ca5, e12734af (repo enable --local-only; an ordinary enable's digests pinned byte-stable); Task 3 83f365cd (the publication gate, publication_off, the re-entry gate, four goldens; its design checkpoint approved before code with rulings 3-1 to 3-8); Task 4 3542bb7a (every poll refuses in poll_probed, host observe, the desktop scheduler); Task 5 d9357f20 (comment add answers not_requested, operation resume refuses remote targets).

Tests run so far: only each task's own tests and the named unchanged ones, by exact name; static gates clean at each commit. The fast and SSH tiers run once at Task 11. Main has not moved (cb3721d7). Next: Task 6, the reads.