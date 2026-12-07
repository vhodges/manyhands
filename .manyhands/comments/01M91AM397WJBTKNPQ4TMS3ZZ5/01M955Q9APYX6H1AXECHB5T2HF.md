---
id: 01M955Q9APYX6H1AXECHB5T2HF
item_id: 01M91AM397WJBTKNPQ4TMS3ZZ5
created_at: 2026-12-06T07:57:32.439281863Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Tasks 1 to 4 done (the library: definitions, sets and governance, the store), each reviewed; ledger commit c6f50eeb, pushed.

Task 1 (6509a3d7, 826ecdcd): reading at a tip, the workflow, problems, digests; 8 library tests. Task 2 (cc3c4018): agents, take, prompts, cross-references; 4 tests. Task 3 (7ff32f45, 30e2db02, f3c9398c): URLs, definition sets, governance; 3 tests (34 governance rows). Task 4 (07a37780, e69964c9, 0cc2b22a, 5baca7df): the store, waiting, approved coverage, diffs; 13 tests. Every new test ran red first and green by exact name; fmt and clippy -D warnings clean at each commit. No fast or SSH tier yet (Task 12).

Reviews: Task 3's (Opus) found 2 Critical and 1 Important in governance, Task 4's 3 Important in the store plus 2 more in re-reviews; all fixed and re-reviewed. Rulings that apply the owner's decisions to cases the design did not name: 3-4, a registration's URL comes from its local primary's configuration, and with approvals read a configured registration without a URL is unreadable (decisions 9, 13, 15); 3-5, a never-fetched clone of a hub merges into its fetched clone's source; 3-7, a pending enable setup is no set and not unreadable; 4-2, every approval names the reviewed digest and the stored state it replaces, checked in one transaction. All in the execution ledger.

Next: Task 5 (the pure definition writer).