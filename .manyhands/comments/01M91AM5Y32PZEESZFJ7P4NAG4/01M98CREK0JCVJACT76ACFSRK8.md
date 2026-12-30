---
id: 01M98CREK0JCVJACT76ACFSRK8
item_id: 01M91AM5Y32PZEESZFJ7P4NAG4
created_at: 2026-12-07T13:58:13.787232862Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Tasks 7 and 8 checkpoint, Wave 07 Cycle 05 (vh-j4qek): the approval check is complete.

Task 7, steps 1, 2, 3 and 5 (`977c56b3`): test-first with a design checkpoint. A fresh reviewer on the most capable model found all 29 rows right and the account of K-18 sound, with amendments: name concurrent approvals per ruling X-10, two step-3 rows (a dispatcher commit that sets the close status; a recorded worker commit with no start status), and the setter test reading both records. The owner decided four questions there (decisions 11 to 14): a later approval cures two concurrent ones; a commit at the factory's address the store does not hold as published voids the approval (fails closed); a Cycle 06 obligation fixes the dispatcher's identity; a malformed tree in old history is a Known Limit. 34 rows green; the task review approved it with no Critical or Important finding.

Task 8, the file-by-file merge and step 4 (`e736b48f`, fixes `70b0474f`, `b7331eec`): `merge::file_merge` holds the Cycle's one `unsafe` block, around libgit2's text merge, which reads no attributes; step 4 compares T with what was approved and checks T's merge with the primary. The review found the `unsafe` block memory-safe on every path, and one real bug: a front-matter key with a YAML tag (`!x status`) slipped past the comparison; keys and nulls are now matched exactly. The owner decided two questions (decisions 15 and 16): a file over 1,000,000 lines (besides 16 MiB) changed on both sides is a conflict, bounding xdiff's memory; and a key added to the ticket's front matter after the approval voids it even when null, other than `parent` and `deps`. The re-review confirmed all fixes against the libgit2 and serde_yaml sources.

Next: Task 9: the RFC and PRD amendments (D-1 to D-3, with decisions 10 to 16), revision 7 of the Cycle document recording decisions 10 to 16, then the security review of the whole branch on the most capable model. 36 Minor findings are deferred to the final review (ledger D-1 to D-36). Ledger at `5d1e7ff3`.