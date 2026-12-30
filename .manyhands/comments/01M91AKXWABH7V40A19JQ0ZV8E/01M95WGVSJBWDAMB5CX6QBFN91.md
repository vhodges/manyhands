---
id: 01M95WGVSJBWDAMB5CX6QBFN91
item_id: 01M91AKXWABH7V40A19JQ0ZV8E
created_at: 2026-12-06T14:35:59.863922681Z
created_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: comment
---
Review-ready, 2026-12-06. Tasks 0 to 8 are complete on the ticket branch; Task 6b did not run, since Cycle 04 has not landed (R-12). The code's last change is `40314cfa`; the branch head, `dd6e6c7d`, adds the execution ledger's record of the on-screen check. `origin/main` is `bf58dbc1`, already merged, and `git merge-tree --write-tree HEAD origin/main` is clean.

Reviews: each of Tasks 1 to 7 was approved by its task review, Task 7 after one fix round. The final whole-branch review (Opus) of `bf58dbc1..5687f4df`: ready to merge, 0 Critical, 0 Important, 7 Minor. The fix wave, `40314cfa`, took Minors 1, 3, 4, 5 and 7 and the keyboard walk over its Tab limit; its scoped re-review (Sonnet) found all six addressed, with 2 Minor parked (a stale doc line on `save_blocked`, one comment's old wrap). Minors 2 (a footnote) and 6 (per-frame work) stay open.

Tests: the static gates (check, fmt, clippy over all targets and features, and clippy of the desktop binary) clean on `5687f4df`. The fast tier with `--no-fail-fast` on `5687f4df` (7109 s): every target green except `--bin manyhands`, 2092 passed and 5 failed: `continue_editing_after_done_by_keyboard_alone`, over its Tab limit after the two new menus (fixed by E-14, `TAB_LIMIT` 40 to 50, X-4), and four scheduler tests that fail under load and pass alone. After the fix wave, `--bins` on `40314cfa` (2205 s): `--bin manyhands` 2094 passed and 3 failed, the same scheduler load flakes, each passing alone by exact name; `--bin manyhands-cli` 347 passed; `--lib drafts::` 70 passed. SSH tier: none, since the branch touches no path in AGENTS.md's table.

On-screen check (A11): the owner ran it on their laptop, from a script that builds the ticket branch and seeds a throwaway repository with `HOME` and `XDG_DATA_HOME` in a temporary directory (X-5; the Cycle document's decision 8). All seven items pass. Show all and Clear filters appear only where they apply, and the All segment chooses only the lifecycle, as before this Cycle; the owner keeps that behaviour.

Rulings made in execution, each with its cost if wrong, are in the execution ledger, `docs/plans/2026-12-05-wave-07-cycle-02-desktop-ticket-fields-execution.md`: X-1, a `large_enum_variant` allow; X-2, where the create test lives; X-3, the chip test split; X-4, `TAB_LIMIT` (E-14); X-5, the seeded throwaway repository on the laptop; the fix wave's scope; and the parked re-review minors. The Cycle document's revision 8 records acceptance rows A1 to A11 as met, with their tests; A10's Wave 07 boxes wait for the close.

Next: the owner's review. Before the close, this session tells the Cycle 04 session and checks `origin/main` for Cycle 04 (R-12). If Cycle 04 has merged, main is merged here, Task 6b wires the definitions' queues, the targets both Cycles changed run again, and the owner approves again. Then status `done`, the `ticket close` preview for the owner, and after the close the Wave 07 document's boxes (D-4) and the documents' promotions, each with the owner's go-ahead.