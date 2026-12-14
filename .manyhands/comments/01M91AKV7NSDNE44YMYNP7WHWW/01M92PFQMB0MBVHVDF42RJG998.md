---
id: 01M92PFQMB0MBVHVDF42RJG998
item_id: 01M91AKV7NSDNE44YMYNP7WHWW
created_at: 2026-12-05T08:52:47.926369679Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-05. The branch is `manyhands/ticket/01M91AKV7NSDNE44YMYNP7WHWW` at `71bb45e5`, published; `origin/main` is still `cb3721d7` and `git merge-tree` against it is clean.

What the branch does: tickets gain `queue`, `priority` and `assignee`, and a read-only worker record (`worker`, `worker_since`). The canonical reader checks each form and reports a bad value as a problem (`invalid_queue`, `invalid_priority`, `invalid_assignee`, `invalid_worker`) on an otherwise readable ticket (Task 1, `1397a443`). The index stores the five values and their problems, and lists and show carry them as five top-level, nullable keys (Tasks 2a and 2b, `7e0ae9ae`, `297064a6`). Human `ticket show` prints them after `Team:` (Task 3, `e0825822`). `ticket create` and `ticket save` set, clear and keep the three writable fields, with the binding refusing a bad value before it reads anything and the request digest covering them only when present (Tasks 4 and 5, `1244f0b9`, `fe23147c`). `ticket list`, `ready`, `blocked` and `plan` filter by them, with repeatable "any of" flags and `--no-queue` and `--no-assignee` (Task 6, `9ba54da6`). Ready work, blocked work and each plan batch go by priority then ID, and `ticket list --order priority` is new (Task 7, `bcd1de70`). The four RFCs and both skill trees are amended (Task 8, `f6be52bd`, `cd96b621`).

Reviews: every task had its own review, spec compliant and approved; Task 8's one Important finding (text in the wrong CLI-contract column) was fixed in one round. The whole-branch review (Opus 5.5) found no Critical or Important defect and asked for one fix wave of Minor items; that wave (`fab206ac`, `f6135943`) took them all and the gate's one real failure, and its scoped re-review found every item addressed and nothing new.

Review-ready gate on `076ba2e9`, 2026-12-05 04:29 to 07:31Z: `cargo check`, `cargo fmt --check` and `cargo clippy -D warnings` clean. Fast tier (all 27 integration targets plus `--lib` and `--bins`) in 1 h 53 min: 6787 passed, 4 failed. One was real: `an_index_from_before_relationships_gains_only_what_it_lacks_and_is_marked` still expected the column count from before the five new columns; the fix wave corrected the expected count (named edit E-16). The other three are the desktop scheduler tests that fail under load; run alone on the same tree they pass, and the branch does not touch the scheduler. SSH tier by changed path: `mutation_remote` 811 cases (52 min), `comment_publication` 41 (3 min), `cli_remote` 167 (13 min), all passed.

After the fix wave: the six targets whose code or tests it changed (`--lib`, `manyhands-cli`, `cli`, `local_authoring`, `mutation_replay`, `read_items`) ran again on `f6135943` in 1 h 7 min: 3570 passed, 0 failed, and the static gates are clean. The SSH targets were not rerun: the fix wave changed only comments and a test-only module under the paths that select them, so the library they link is unchanged.

Named test edits: E-1 to E-13 as approved. Three more under the plan's rule, none weakening an assertion: E-14 (the blocked order in `ticket_blocked_matches_its_schema_and_golden` follows the new order), E-15 (an added assertion of exactly which CLI options repeat), E-16 (above).

Rulings I made in execution are X-1 to X-10 in the execution ledger (`docs/plans/2026-12-04-wave-07-cycle-01-ticket-fields-execution.md`), each with its cost if wrong. One to know about: an older build that reads an index this build migrated sees `unknown_problem` for a field problem, and its lists do not show the five keys at all, since this build stores them in their own columns rather than in `unknown_metadata`. That is the read side of known limit K-8 (decision 10's mixed-build window); K-8's text gains it at closure.

The Cycle document's Acceptance rows A1 to A10 are marked passed, each with its tasks, commits and tests (revision 7, `da261935`, published).

Remaining, each with your go-ahead: your review; then `ticket close` (I will show its preview first); then the Wave 07 document's boxes (D-6) and promoting the Cycle, design and plan documents; native CI after the merge, if you want it dispatched.