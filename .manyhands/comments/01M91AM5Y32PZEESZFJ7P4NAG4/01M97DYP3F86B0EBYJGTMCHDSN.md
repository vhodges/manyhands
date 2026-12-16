---
id: 01M97DYP3F86B0EBYJGTMCHDSN
item_id: 01M91AM5Y32PZEESZFJ7P4NAG4
created_at: 2026-12-07T04:59:52.367317603Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Tasks 1 to 3 checkpoint, Wave 07 Cycle 05 (vh-j4qek), with Task 3's design checkpoint.

Task 1, the factory's identities (`cf7012e1`): `src/factory/identity.rs`; the desktop's `is_person` now calls `is_factory_address` (R-11). Red against two fixed stubs, then green; the two desktop tests unchanged and green. Review: approved, 3 Minor deferred.

Task 2, repository checks and rule 2 (`7005512a`, fix `ae8f320b`): `history.rs` (repository checks, a bounded `Reader`, `reachable`, `is_ancestor`), the test fixture, and `guard.rs` with the public types and steps 1 to 4. Three tables (8, 12 and 27 rows), each red against a pass and a refuse stub, then green. Review (most capable model): one Important finding, fixed in one round and confirmed by a scoped re-review: `reachable`'s pending stack could grow to gigabytes from commits naming thousands of parents; a commit is now marked seen when queued and queued commits count against the limit. Rulings: `too_many_commits` names the repository (X-2); `guard.rs` stays one file (X-3).

Task 3, validated trees, bounds, folding and rule 1 (`023efeb5`): `icu_normalizer` 2.3 added (lock changed only in the root package's list); `paths.rs` (`fold`, `special_fold`); tree validation and the K-3 counters in `history.rs`; rule 1 in `guard.rs`. Five tables, each red against two stubs before the code, then green with Task 2's three. Design checkpoint, reviewed by a fresh reviewer on the most capable model: sound with amendments, all applied: a shared subtree is judged on every route it is reached by, through a stored height and longest path per tree (the review built depth and path inputs that slipped the bounds as first worded); distinct trees counted by one set; a tree whose size is not that of its canonical entries is malformed, so `+100644` and zero-padded modes refuse (ruling X-5: a legacy zero-padded tree in the primary then refuses every run, a Known Limit to add); a packed oversize tree refuses from its header; every stub removed. No bound value changed. The snapshot's work bound for Task 4 is settled within K-3's existing values (ruling X-4): per-tree leaf counts and stored non-empty children, so a snapshot refuses before enumerating and never enters an empty folder. Task review: approved, 5 Minor deferred.

Notes carried forward: no K-3 total bounds the bytes of new commits, and header reads follow packed delta chains, so Cycle 07's pack bound (obligation 9) should also bound delta depth; for Task 9's security review, a commit with two author lines. 13 Minor findings are deferred to the final review (ledger D-1 to D-13). No full test tier has run yet; that is Task 10.

Ledger at `7e23207e`. Next: Task 4, rules 3 and 6.