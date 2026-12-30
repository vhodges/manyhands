---
id: 01MA7XC50FHH1QMEDSSAVBEXC3
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T19:45:07.885747938Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 7b done, 2026-12-19 (`b119c385`, `77f9248d`, `5eff4475`, `5fd74f1f`; the ledger has the table): of Windows' 87 remaining failures, 80 fixed in the tests (roots compared without the library's canonical form; the remote-sync fixtures' short-name roots; a file snapshot reading files Windows byte-locks; a Unix path literal; a `\\`-joined path; the text-golden redaction), 3 by two product edits in `read/items.rs` that change no contract (an invalid worktree's problem path written with `/`; a moved-away repository reads `repository_inaccessible` on Windows as on Unix), 2 left for the key-store diagnostic. Two more gates for the owner at review: `mutation_remote`'s `c4_conflict_read_hostile_path` and `c4_resume_hostile_path` off Windows, which cannot name a file with ESC or LF. Also for the owner at review: the remote-sync fixtures keep the verbatim form on Windows, a deviation from R-4's letter. Task review (Opus): one Important finding (a constant unused on Windows by a gate), fixed in one round. Next: the second filtered run, then Task 9.