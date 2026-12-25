---
id: 01MA7FDC4BJPSFSCQ4NBQWDK4Y
item_id: 01MA4X8FVDZ4VH3KHZMAE4Q3Q6
created_at: 2026-12-19T15:41:07.100032947Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Task 2 done, 2026-12-19 (`0f741cf4`, `b1fcf909`, `fa0b6cd3`, `f78e0a0b`; the ledger at `76cd5684` has the detail). Retirement builds every path it checks under the common directory on the canonical root's `.git`, through `common_path`, after a one-sided `is_at` check of libgit2's common directory (design Part B2); the worktree, the item file and the recorded links keep their form. The O-3 guard (8 rows) and a new `.git`-swap table pin the refusals as `Err` with `RecoveryRequired`; an uncommitted mutant without the `is_at` made the branch-only rows fail. One case became stricter, as O-4 intends: a `.git` file naming a separate Git directory inside the root, accepted before, is now refused. `--lib repository::context_retirement`: 164 passed.

The source scan (design Part C, decision 8): `scan(root)` with a tree test, a planted-line test and a guarded-member test. The sites it listed, each keeping its answer: converted `factory/setup.rs:1058` (`same`; two failed canonicalizations no longer compare equal, which only a race can reach), `cleanup.rs:718` and `:892`, `discovery.rs:1153` and its registered-path pair, `mutation/bind/mod.rs:118`, `read/items.rs:2554`, `read/resolve.rs:153` and `:162`, `remote/poll.rs:157-211` (stored-derived and already-canonical sides through `is_at`, two reported sides through `same`), `repository.rs:13002` and `validate_context_worktree_identity`; `remote/sync.rs`'s two `workdir()` uses hoisted, removing a false match; allowlisted as same-source only `factory/history.rs:269`.

Reviews: the design checkpoint (fresh, Opus) asked for stronger O-3 rows and the `.git`-swap table; the task review (Opus) found the scan's `#[cfg(test)]` blanker hiding product code after guarded fields and variants, fixed in one round with three smaller gaps; re-review clean. Windows-only pieces (the `under` prefix row, `mklink_native`) wait for the filtered run after Task 4. Next: Task 3, test-side paths.