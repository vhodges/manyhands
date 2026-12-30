---
id: 01MA7JTY5YVZ27X5XR1DR7BHMZ
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T16:40:57.802588335Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 4 done, 2026-12-19 (`ce655ec7`, `ff6805dc`, `6bd185bf`; the ledger has the detail). `.gitattributes` begins `* text=auto eol=lf`: no index content changed, `--renormalize` staged only the file, the release scripts' 272 tests pass.

Causes under `core.autocrlf=true` (run A), each recorded with its failing run before its fix: three product functions compared a checked-out file with its blob without Git's filters, discovery's `configuration_blob_oid`, `repository.rs`'s `ensure_configuration_path_clean` and retirement's `compare_local_proof` (found by the audit; it decides whether a person edited a file before retirement removes it, and still catches a real edit, a CRLF-only change in a `-text` file and a binary file), and `committed_configuration_matches_worktree` had the same defect; they now compare through Git's checkout filter (`integration/filtered.rs`). Three tests only assumed LF, and the closure `Peer` fixture pinned `core.autocrlf=false` (removed: nothing pins now). The six run-A failures and a new clone-then-retire test pass under the setting and without it. Task review (Opus): approved.

Found by the review and outside decision 11's scope (setup, closure, retirement), so taken to the owner under the stop rule: `mutation/observe.rs`'s `is_committed` compares raw bytes with a blob, so under `core.autocrlf=true` the editing verbs (ticket save and slug, context prepare, repair, the document verbs) would answer `worktree_not_clean` for a primary file Git checked out.