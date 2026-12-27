---
id: 01M9JPY09SDR6ZK56PAW0WQV6E
item_id: 01M9BTJTH2JDEB6X5H54W11P45
created_at: 2026-12-11T14:08:26.552304665Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Merged with Cycle 07, 2026-12-11. Review-ready again at `3cf8df72` on the ticket branch (pushed). Cycle 07 merged to main first (`add81c63`, then documents-only `b669db57`), so this branch carried the merge: main merged in as `cbb21a59` (22 files in conflict, each resolved by keeping both sides) and `2f8b714d`. Cycle 07's merge checklist, items 1 to 9, is done. `git merge-tree --write-tree HEAD origin/main` is clean.

Owner decisions (2026-12-11): 15, a run that ends `failed:harness_failed` does not reach the host (a failure to start, which backs the host off, charged neither to `max_runs` nor as a run without a commit); 16, Cycle 07 merges first and this branch carries the merge, retested with the narrower set rather than the whole fast tier.

Rulings: M-1, `status_with_harnesses` keeps Cycle 07's signature; M-2, the unreleased `rails` migration writes `reached_host` 0 for an old `harness_failed` run; M-3, a `harness_failed` run does not move the factory conditions' baseline; M-4 (the review's Important finding), a run the dispatcher ended during Cycle 07's `prepare` is recorded with the host's end (`failed:prepare_failed`), not as `stopped` or `timed_out`. Named edits E-21 to E-39 are listed in the execution ledger's section "Merge With Cycle 07".

Gates at `afb17e7b`: static gates clean; `--lib factory::` 229, `--bin manyhands-cli` 394, `cli` 551, `mutation_contract` 53, `read_contract` 74 passed; SSH: this Cycle's case `remote_polling::factory_publishes_and_closes_over_ssh` 1, `mutation_remote` 811, `cli_remote` 167 passed. The later commits `0e7583be` and `604693ef` change comments, RFC text and one CLI test, which passed by exact name with fmt and clippy.

Review: one review on the most capable model (spec met on all nine items and ruling M-3; 0 Critical, 1 Important, 10 Minor), a fix round and a text round, each with a scoped re-review; nothing is left open. The Cycle document (revision 6: decisions 15 and 16, the sentences the merge made false, two Known Limits) and the design (amendment 12) are saved and published on their branches.

After the close: Cycle 07's Cycle document Known Limit "No timeout yet" becomes false once this branch lands, and is corrected with the other promotions.